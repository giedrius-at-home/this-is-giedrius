//! Three parts that every runtime has, written from nothing but the
//! standard library: allocators, a thread pool and lock-free queues.
//!
//! The three modules are the whole public interface, and the tests in
//! `tests/` are its specification. Work through the milestones in order
//! (see `README.md`):
//!
//! 1. [`alloc::Bump`]: an arena over a fixed buffer.
//! 2. [`alloc::Heap`]: a free list that splits blocks and joins them again.
//! 3. [`alloc::SpinLock`] and [`alloc::LockedHeap`]: the same heap as the
//!    allocator under `Vec`, `String` and `HashMap`.
//! 4. [`pool::ThreadPool`]: workers, a queue behind a `Mutex` and a
//!    `Condvar`, a clean shutdown.
//! 5. [`pool::ThreadPool::map`]: results from the pool, in order, from
//!    closures that borrow.
//! 6. [`queue::spsc`]: a ring between one producer and one consumer, with
//!    atomics only.
//! 7. [`queue::Mpmc`]: a queue between many producers and many consumers,
//!    and [`pool::ThreadPool::lock_free`], the pool run on it.
//!
//! # The rule for `unsafe`
//!
//! This crate needs `unsafe`: an allocator hands out raw memory, and a
//! lock-free queue shares slots between threads without a lock. The rule
//! is the one from the lesson on unsafe Rust, and Clippy enforces its
//! first half (`undocumented_unsafe_blocks` is denied in `Cargo.toml`):
//!
//! - every `unsafe` block is as small as it can be and carries a
//!   `// SAFETY:` comment that says why the operation is sound **here**,
//!   in terms of an invariant that the type keeps;
//! - every `unsafe fn` and `unsafe impl` documents what its caller, or
//!   the trait, is promised and must promise;
//! - nothing outside the module can break an invariant through the safe
//!   interface. If safe code using your type can cause undefined
//!   behaviour, the type is wrong, whatever the tests say.

// A parameter of a `todo!()` body is unused until you write the body.
// Delete this line when the last `todo!` is gone.
#![allow(unused_variables)]

pub mod alloc;
pub mod pool;
pub mod queue;
