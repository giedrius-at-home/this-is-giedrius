//! Bounded queues that pass values between threads with atomics and no
//! lock: a ring for one producer and one consumer, and a queue for many
//! of each.
//!
//! Both are **bounded** (a fixed number of slots, allocated once),
//! **first in, first out**, and never block: a push on a full queue hands
//! the value back, and a pop on an empty one answers `None`. What to do
//! then (try again, yield, sleep, drop the value) is the caller's choice.
//!
//! # The two indices
//!
//! Each queue has an index where the next value is taken (the head) and
//! one where the next value is put (the tail). Let them count up for
//! ever and never wrap them to the capacity: the slot of index `i` is
//! `i mod capacity`, the queue holds `tail - head` values, it is empty
//! when the two are equal and full when they are `capacity` apart. An
//! index that is wrapped cannot tell full from empty, which is how a
//! first attempt ends up with a queue of `capacity - 1` places.
//!
//! The capacity is always a power of two: `i mod capacity` is then a
//! mask, and the arithmetic stays right when the `usize` itself
//! wraps.

use std::cell::UnsafeCell;
use std::fmt;
use std::mem::MaybeUninit;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

// ---------------------------------------------------------------------
// Milestone 6: one producer, one consumer
// ---------------------------------------------------------------------

/// The size in bytes that [`CachePadded`] rounds a value up to.
///
/// A cache line is 64 bytes on most x86-64 and ARM processors, and 128
/// bytes on Apple's (`sysctl hw.cachelinesize` on a Mac,
/// `getconf LEVEL1_DCACHE_LINESIZE` on Linux). Intel's processors also
/// fetch lines in neighbouring pairs. 128 is right on all of them.
pub const CACHE_LINE: usize = 128;

/// A value alone on its cache lines: aligned to [`CACHE_LINE`], and so
/// padded to a multiple of it.
///
/// The head of a queue is written by the consumer and its tail by the
/// producer. If the two share a line, each write by one thread takes the
/// line from the other's cache, although neither touches the other's
/// index: the false sharing of the first course.
#[derive(Debug, Default)]
#[repr(align(128))]
pub struct CachePadded<T> {
    value: T,
}

impl<T> CachePadded<T> {
    /// `value`, padded. A `const fn`, so that it can be in a `static`.
    pub const fn new(value: T) -> CachePadded<T> {
        CachePadded { value }
    }

    /// The value, without the padding.
    pub fn into_inner(self) -> T {
        self.value
    }
}

impl<T> Deref for CachePadded<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T> DerefMut for CachePadded<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.value
    }
}

/// What the two ends of a ring share.
struct Ring<T> {
    slots: Box<[UnsafeCell<MaybeUninit<T>>]>,
    /// The capacity less one. The capacity is a power of two.
    mask: usize,
    /// The index of the next value to pop. Only the consumer writes it.
    head: CachePadded<AtomicUsize>,
    /// The index of the next value to push. Only the producer writes it.
    tail: CachePadded<AtomicUsize>,
}

// SAFETY: the two handles reach one `Ring` from two threads. The slots
// with an index from `head` up to `tail` hold values and belong to the
// consumer, all others are empty and belong to the producer, and each
// side moves only its own index, after it is done with the slot. So no
// slot is ever used by both threads at once. Values cross from one
// thread to the other, which needs `T: Send` and nothing more.
unsafe impl<T: Send> Sync for Ring<T> {}

impl<T> Ring<T> {
    fn capacity(&self) -> usize {
        self.mask + 1
    }

    /// The slot of index `index`.
    fn slot(&self, index: usize) -> *mut MaybeUninit<T> {
        self.slots[index & self.mask].get()
    }
}

impl<T> Drop for Ring<T> {
    fn drop(&mut self) {
        // Both ends are gone, so nothing races with this.
        let tail = *self.tail.get_mut();
        let mut head = *self.head.get_mut();
        while head != tail {
            // SAFETY: the slots from `head` up to `tail` hold values that
            // were pushed and never popped, and `&mut self` is the only
            // access there is.
            unsafe { (*self.slot(head)).assume_init_drop() };
            head = head.wrapping_add(1);
        }
    }
}

/// A ring with room for `capacity` values and its two ends.
///
/// `capacity` is rounded up to a power of two (5 gives 8), and the ring
/// holds exactly that many values, not one fewer.
///
/// The ring lives until both ends are dropped. Values that are still in
/// it then are dropped, each once: that `Drop` is yours to write, on
/// whatever the two ends share.
///
/// # Panics
///
/// When `capacity` is 0, with a message that contains
/// "at least one value".
pub fn spsc<T>(capacity: usize) -> (Producer<T>, Consumer<T>) {
    assert!(capacity > 0, "a ring has room for at least one value");
    let capacity = capacity
        .checked_next_power_of_two()
        .expect("a capacity that fits in memory");
    let ring = Arc::new(Ring {
        slots: (0..capacity)
            .map(|_| UnsafeCell::new(MaybeUninit::uninit()))
            .collect(),
        mask: capacity - 1,
        head: CachePadded::new(AtomicUsize::new(0)),
        tail: CachePadded::new(AtomicUsize::new(0)),
    });
    (
        Producer {
            ring: Arc::clone(&ring),
        },
        Consumer { ring },
    )
}

/// The end of a ring that puts values in.
///
/// There is one producer, and the type says so: it cannot be cloned, and
/// [`Producer::push`] takes `&mut self`. It is `Send` exactly when
/// `T: Send`, so it can be moved to the thread that produces.
///
/// The orderings are yours to choose and to defend. The producer is the
/// only writer of the tail, and the consumer reads it to learn which
/// slots hold a value: decide which store publishes what, and which load
/// must see it.
pub struct Producer<T> {
    ring: Arc<Ring<T>>,
}

impl<T> Producer<T> {
    /// Put `value` in the ring, or give it back in `Err` when the ring
    /// is full.
    pub fn push(&mut self, value: T) -> Result<(), T> {
        let ring = &*self.ring;
        // Only this thread writes the tail, so any ordering reads it.
        let tail = ring.tail.load(Ordering::Relaxed);
        // `Acquire` pairs with the consumer's `Release` store of the
        // head: a slot counted as free here has been read out already.
        let head = ring.head.load(Ordering::Acquire);
        if tail.wrapping_sub(head) == ring.capacity() {
            return Err(value);
        }
        // SAFETY: the slot of `tail` is empty and the producer's: the
        // consumer only reads slots below the tail it has seen, and this
        // slot is not below it until the store that follows.
        unsafe { (*ring.slot(tail)).write(value) };
        // `Release` publishes the write above: a consumer whose
        // `Acquire` load sees this tail also sees the value in the slot.
        ring.tail.store(tail.wrapping_add(1), Ordering::Release);
        Ok(())
    }

    /// How many values the ring holds (the capacity asked for, rounded
    /// up to a power of two).
    pub fn capacity(&self) -> usize {
        self.ring.capacity()
    }

    /// How many values are in the ring. With the consumer at work on
    /// another thread this is a moment's truth: by the time you use it,
    /// there may be fewer, though never more.
    pub fn len(&self) -> usize {
        let tail = self.ring.tail.load(Ordering::Relaxed);
        let head = self.ring.head.load(Ordering::Acquire);
        tail.wrapping_sub(head)
    }

    /// Whether the ring holds no value.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The end of a ring that takes values out, in the order they were put
/// in. One consumer: not `Clone`, [`Consumer::pop`] takes `&mut self`,
/// and it is `Send` exactly when `T: Send`.
pub struct Consumer<T> {
    ring: Arc<Ring<T>>,
}

impl<T> Consumer<T> {
    /// Take the oldest value out of the ring, or `None` when it is
    /// empty.
    pub fn pop(&mut self) -> Option<T> {
        let ring = &*self.ring;
        // Only this thread writes the head.
        let head = ring.head.load(Ordering::Relaxed);
        // `Acquire` pairs with the producer's `Release` store of the
        // tail: every slot below this tail holds its value in full.
        let tail = ring.tail.load(Ordering::Acquire);
        if head == tail {
            return None;
        }
        // SAFETY: `head` is below the tail just seen, so its slot holds
        // a value the producer finished writing, and the producer does
        // not touch it again until the head has moved past it.
        let value = unsafe { (*ring.slot(head)).assume_init_read() };
        // `Release`: the producer that sees this head may reuse the slot,
        // and the read above is done by then.
        ring.head.store(head.wrapping_add(1), Ordering::Release);
        Some(value)
    }

    /// The same as [`Producer::capacity`].
    pub fn capacity(&self) -> usize {
        self.ring.capacity()
    }

    /// How many values are in the ring. With the producer at work on
    /// another thread there may be more by the time you use it, though
    /// never fewer.
    pub fn len(&self) -> usize {
        let head = self.ring.head.load(Ordering::Relaxed);
        let tail = self.ring.tail.load(Ordering::Acquire);
        tail.wrapping_sub(head)
    }

    /// Whether the ring holds no value.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<T> fmt::Debug for Producer<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Producer")
            .field("capacity", &self.capacity())
            .field("len", &self.len())
            .finish()
    }
}

impl<T> fmt::Debug for Consumer<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Consumer")
            .field("capacity", &self.capacity())
            .field("len", &self.len())
            .finish()
    }
}

// ---------------------------------------------------------------------
// Milestone 7: many producers, many consumers
// ---------------------------------------------------------------------

/// One slot of an [`Mpmc`]: a place for a value, and the number that
/// says whose turn it is.
struct Slot<T> {
    /// The turn: equal to an index `i` of this slot when the slot is
    /// empty and waits for the push with ticket `i`, and `i + 1` when it
    /// holds that push's value and waits for the pop with ticket `i`.
    turn: AtomicUsize,
    value: UnsafeCell<MaybeUninit<T>>,
}

/// A bounded queue for any number of producers and consumers, after
/// Dmitry Vyukov's bounded MPMC queue. Read his description (on his
/// site, 1024cores.net) beside this one: it is the specification of
/// this milestone.
///
/// With several producers, a shared tail is not enough: two of them
/// would read the same index and write the same slot. So every push
/// first **claims** an index, by moving the tail forward with a
/// compare-and-exchange, and the index it wins is its ticket: the slot
/// is then that thread's alone to write. Pops claim tickets from the
/// head the same way.
///
/// What a claimed ticket does not say is whether the slot is ready: the
/// push with ticket `i` may have claimed its slot and not yet written
/// it when the pop with ticket `i` arrives. So each slot carries a
/// number of its own, its turn:
///
/// - the slot at position `p` starts with the turn `p`;
/// - a push may claim ticket `i` only when the slot's turn is `i`.
///   After it has written its value, it sets the turn to `i + 1`;
/// - a pop may claim ticket `i` only when the slot's turn is `i + 1`.
///   After it has read the value out, it sets the turn to
///   `i + capacity`, which is the ticket of the next push that will
///   use this slot;
/// - a push that finds the turn behind its index sees a full queue, and
///   a pop that finds the turn behind `index + 1` sees an empty one. A
///   turn that is ahead means another thread has claimed the ticket
///   since the index was read: read the index again.
///
/// The turns are compared as differences that may be negative, so cast
/// the difference to `isize`; the indices wrap like those of the ring.
///
/// `capacity` is rounded up to a power of two and is **2 at the least**:
/// work out what a turn of `i + 1` would mean in a queue of one slot.
///
/// The queue is `Send` and `Sync` exactly when `T: Send`. `T: Sync` is
/// not asked for: a value is only ever moved in and moved out, and no
/// two threads look at it together.
///
/// One thing to know about a queue like this. A push that has claimed
/// its ticket and not yet written its value holds up the pops behind
/// it: they answer `None` although later pushes have finished. `None`
/// means "nothing can be taken right now", which is a little less than
/// "empty".
///
/// Values still in the queue when it is dropped are dropped with it,
/// each once. You write the `Drop`.
pub struct Mpmc<T> {
    slots: Box<[Slot<T>]>,
    /// The capacity less one. The capacity is a power of two.
    mask: usize,
    /// The ticket of the next pop.
    head: CachePadded<AtomicUsize>,
    /// The ticket of the next push.
    tail: CachePadded<AtomicUsize>,
}

// SAFETY: a slot's value is written by the one push that won the slot's
// ticket and read by the one pop that won it, and the turn number keeps
// the pop after the push and the next push after the pop. So a value is
// only ever moved from thread to thread, which `T: Send` allows.
unsafe impl<T: Send> Send for Mpmc<T> {}
// SAFETY: as above. No method hands out a `&T`, so `T: Sync` is not
// needed.
unsafe impl<T: Send> Sync for Mpmc<T> {}

impl<T> Mpmc<T> {
    /// An empty queue with room for `capacity` values, rounded up to a
    /// power of two and to 2 at the least.
    ///
    /// # Panics
    ///
    /// When `capacity` is 0, with a message that contains
    /// "at least one value".
    pub fn new(capacity: usize) -> Mpmc<T> {
        assert!(capacity > 0, "a queue has room for at least one value");
        let capacity = capacity
            .max(2)
            .checked_next_power_of_two()
            .expect("a capacity that fits in memory");
        Mpmc {
            slots: (0..capacity)
                .map(|position| Slot {
                    turn: AtomicUsize::new(position),
                    value: UnsafeCell::new(MaybeUninit::uninit()),
                })
                .collect(),
            mask: capacity - 1,
            head: CachePadded::new(AtomicUsize::new(0)),
            tail: CachePadded::new(AtomicUsize::new(0)),
        }
    }

    /// Put `value` in the queue, or give it back in `Err` when the queue
    /// is full.
    pub fn push(&self, value: T) -> Result<(), T> {
        // The tail is only a hint of where to look; the slot's turn and
        // the compare-and-exchange decide. So `Relaxed` reads it.
        let mut index = self.tail.load(Ordering::Relaxed);
        loop {
            let slot = &self.slots[index & self.mask];
            // `Acquire` pairs with the `Release` store of the pop that
            // emptied this slot: its read of the old value is done.
            let turn = slot.turn.load(Ordering::Acquire);
            let ahead = turn.wrapping_sub(index) as isize;
            if ahead == 0 {
                // The slot waits for ticket `index`. Claim it.
                match self.tail.compare_exchange_weak(
                    index,
                    index.wrapping_add(1),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        // SAFETY: this thread won ticket `index`, and the
                        // turn said the slot is empty and waits for that
                        // ticket. No other push can win the same ticket,
                        // and no pop takes the slot before the turn
                        // stored below.
                        unsafe { (*slot.value.get()).write(value) };
                        // `Release` publishes the value to the pop whose
                        // `Acquire` load sees this turn.
                        slot.turn.store(index.wrapping_add(1), Ordering::Release);
                        return Ok(());
                    }
                    Err(now) => index = now,
                }
            } else if ahead < 0 {
                // The pop that frees this slot has not happened: full.
                return Err(value);
            } else {
                // Another push claimed this ticket. Look again.
                index = self.tail.load(Ordering::Relaxed);
            }
        }
    }

    /// Take the oldest value out of the queue, or `None` when there is
    /// none to take.
    pub fn pop(&self) -> Option<T> {
        let mut index = self.head.load(Ordering::Relaxed);
        loop {
            let slot = &self.slots[index & self.mask];
            // `Acquire` pairs with the `Release` store of the push that
            // filled this slot: its value is written in full.
            let turn = slot.turn.load(Ordering::Acquire);
            let ahead = turn.wrapping_sub(index.wrapping_add(1)) as isize;
            if ahead == 0 {
                match self.head.compare_exchange_weak(
                    index,
                    index.wrapping_add(1),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        // SAFETY: this thread won ticket `index`, and the
                        // turn said the slot holds the value of the push
                        // with that ticket. No other pop can win it, and
                        // no push writes the slot before the turn stored
                        // below.
                        let value = unsafe { (*slot.value.get()).assume_init_read() };
                        // The slot is free for the push one lap on.
                        slot.turn.store(
                            index.wrapping_add(self.mask).wrapping_add(1),
                            Ordering::Release,
                        );
                        return Some(value);
                    }
                    Err(now) => index = now,
                }
            } else if ahead < 0 {
                // The push for this ticket has not finished, or has not
                // begun: nothing to take.
                return None;
            } else {
                index = self.head.load(Ordering::Relaxed);
            }
        }
    }

    /// How many values the queue holds when full.
    pub fn capacity(&self) -> usize {
        self.mask + 1
    }

    /// How many values are in the queue: exact while no other thread is
    /// pushing or popping, a moment's estimate between 0 and the
    /// capacity otherwise.
    pub fn len(&self) -> usize {
        // Two loads are not one moment: between them other threads may
        // push and pop, so the difference is kept within what a queue
        // can hold.
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Relaxed);
        let held = tail.wrapping_sub(head) as isize;
        held.clamp(0, self.capacity() as isize) as usize
    }

    /// Whether [`Mpmc::len`] is 0.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl<T> Drop for Mpmc<T> {
    fn drop(&mut self) {
        // `&mut self`: no other thread is left, so every push that
        // claimed a ticket has finished, and `pop` takes each value that
        // remains, once.
        while self.pop().is_some() {}
    }
}

impl<T> fmt::Debug for Mpmc<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Mpmc")
            .field("capacity", &self.capacity())
            .field("len", &self.len())
            .finish()
    }
}
