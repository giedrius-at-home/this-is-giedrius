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

use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};
use std::sync::Mutex;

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
// Milestone 6: the attribute that gives the type its alignment goes here.
pub struct CachePadded<T> {
    // The field is given. It is not read until you write the bodies
    // below; delete the `allow` then.
    #[allow(dead_code)]
    value: T,
}

impl<T> CachePadded<T> {
    /// `value`, padded. A `const fn`, so that it can be in a `static`.
    pub const fn new(value: T) -> CachePadded<T> {
        panic!("not yet implemented: milestone 6: the value, wrapped")
    }

    /// The value, without the padding.
    pub fn into_inner(self) -> T {
        todo!("milestone 6: the value, unwrapped")
    }
}

impl<T> Deref for CachePadded<T> {
    type Target = T;

    fn deref(&self) -> &T {
        todo!("milestone 6: the value, shared")
    }
}

impl<T> DerefMut for CachePadded<T> {
    fn deref_mut(&mut self) -> &mut T {
        todo!("milestone 6: the value, exclusive")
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
    todo!("milestone 6: the slots, the two indices, and a handle for each end")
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
    // Milestone 6: your fields, in place of this one. It is here so that
    // the starter compiles, and it makes the type `Send` when `T: Send`,
    // which is what the tests ask for. Both ends must reach the same
    // slots and the same two indices, whichever is dropped first.
    _values: PhantomData<T>,
}

impl<T> Producer<T> {
    /// Put `value` in the ring, or give it back in `Err` when the ring
    /// is full.
    pub fn push(&mut self, value: T) -> Result<(), T> {
        todo!("milestone 6: write the slot at the tail, then publish it")
    }

    /// How many values the ring holds (the capacity asked for, rounded
    /// up to a power of two).
    pub fn capacity(&self) -> usize {
        todo!("milestone 6: the number of slots")
    }

    /// How many values are in the ring. With the consumer at work on
    /// another thread this is a moment's truth: by the time you use it,
    /// there may be fewer, though never more.
    pub fn len(&self) -> usize {
        todo!("milestone 6: the tail less the head")
    }

    /// Whether the ring holds no value.
    pub fn is_empty(&self) -> bool {
        todo!("milestone 6: is the length zero?")
    }
}

/// The end of a ring that takes values out, in the order they were put
/// in. One consumer: not `Clone`, [`Consumer::pop`] takes `&mut self`,
/// and it is `Send` exactly when `T: Send`.
pub struct Consumer<T> {
    // Milestone 6: your fields, in place of this one.
    _values: PhantomData<T>,
}

impl<T> Consumer<T> {
    /// Take the oldest value out of the ring, or `None` when it is
    /// empty.
    pub fn pop(&mut self) -> Option<T> {
        todo!("milestone 6: read the slot at the head, then free it")
    }

    /// The same as [`Producer::capacity`].
    pub fn capacity(&self) -> usize {
        todo!("milestone 6: the number of slots")
    }

    /// How many values are in the ring. With the producer at work on
    /// another thread there may be more by the time you use it, though
    /// never fewer.
    pub fn len(&self) -> usize {
        todo!("milestone 6: the tail less the head")
    }

    /// Whether the ring holds no value.
    pub fn is_empty(&self) -> bool {
        todo!("milestone 6: is the length zero?")
    }
}

// ---------------------------------------------------------------------
// Milestone 7: many producers, many consumers
// ---------------------------------------------------------------------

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
    // Milestone 7: your fields, in place of this one. It is here so that
    // the starter compiles: it gives the queue the `Send` and `Sync` of
    // a `Mutex<T>`, which are the ones the tests ask for. Your own fields
    // will not, until you write the two `unsafe impl`s.
    _values: PhantomData<Mutex<T>>,
}

impl<T> Mpmc<T> {
    /// An empty queue with room for `capacity` values, rounded up to a
    /// power of two and to 2 at the least.
    ///
    /// # Panics
    ///
    /// When `capacity` is 0, with a message that contains
    /// "at least one value".
    pub fn new(capacity: usize) -> Mpmc<T> {
        todo!("milestone 7: the slots, each with its first turn, and the two indices")
    }

    /// Put `value` in the queue, or give it back in `Err` when the queue
    /// is full.
    pub fn push(&self, value: T) -> Result<(), T> {
        todo!("milestone 7: claim a ticket at the tail, write the slot, pass the turn on")
    }

    /// Take the oldest value out of the queue, or `None` when there is
    /// none to take.
    pub fn pop(&self) -> Option<T> {
        todo!("milestone 7: claim a ticket at the head, read the slot, pass the turn on")
    }

    /// How many values the queue holds when full.
    pub fn capacity(&self) -> usize {
        todo!("milestone 7: the number of slots")
    }

    /// How many values are in the queue: exact while no other thread is
    /// pushing or popping, a moment's estimate between 0 and the
    /// capacity otherwise.
    pub fn len(&self) -> usize {
        todo!("milestone 7: the tail less the head, kept within the capacity")
    }

    /// Whether [`Mpmc::len`] is 0.
    pub fn is_empty(&self) -> bool {
        todo!("milestone 7: is the length zero?")
    }
}
