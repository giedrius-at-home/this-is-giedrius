//! Exercise 7: a counter that loses updates, and three that do not.
//!
//! Every function starts `threads` threads, has each add 1 to one shared
//! counter `each` times, and returns what the counter holds at the end.
//! The right answer is `threads × each`.
//!
//! `racy` is given, and it is wrong. The work: write the other three.
//!
//! ```text
//! cargo test --test e7
//! cargo run --release --bin counter
//! ```

use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::Relaxed;
use std::thread;

/// Loads, adds 1 and stores, as three separate steps.
///
/// Each load and each store is atomic, so this is no data race and safe
/// Rust accepts it. Nothing makes the three steps one, and another thread
/// may store between this thread's load and its store.
pub fn racy(threads: usize, each: u64) -> u64 {
    let count = AtomicU64::new(0);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                for _ in 0..each {
                    let seen = count.load(Relaxed);
                    count.store(seen + 1, Relaxed);
                }
            });
        }
    });
    count.into_inner()
}

/// The same count with one `fetch_add` for each increment.
pub fn atomic(threads: usize, each: u64) -> u64 {
    let _ = (threads, each);
    todo!("e7: one fetch_add for each increment")
}

/// The same count with a compare-exchange loop: load, add 1, and store
/// only if the counter still holds what was loaded; otherwise try again.
pub fn cas(threads: usize, each: u64) -> u64 {
    let _ = (threads, each);
    todo!("e7: a compare_exchange_weak loop for each increment")
}

/// The same count with the counter inside a `Mutex`.
pub fn locked(threads: usize, each: u64) -> u64 {
    let _ = (threads, each);
    todo!("e7: lock a Mutex<u64> for each increment")
}
