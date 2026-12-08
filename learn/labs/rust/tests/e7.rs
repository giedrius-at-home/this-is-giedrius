//! Exercise 7: three counters that lose nothing. The work is in
//! `src/e7_counter.rs`.
//!
//! ```text
//! cargo test --test e7
//! ```

use rust_lab::e7_counter::{atomic, cas, locked};

const THREADS: usize = 4;
const EACH: u64 = 100_000;

#[test]
fn fetch_add_loses_nothing() {
    assert_eq!(atomic(THREADS, EACH), 400_000);
}

#[test]
fn compare_exchange_loses_nothing() {
    assert_eq!(cas(THREADS, EACH), 400_000);
}

#[test]
fn a_mutex_loses_nothing() {
    assert_eq!(locked(THREADS, EACH), 400_000);
}

#[test]
fn one_thread_counts_alone() {
    for count in [atomic, cas, locked] {
        assert_eq!(count(1, 1_000), 1_000);
        assert_eq!(count(3, 0), 0);
    }
}
