//! Milestone 5: results from the pool, in order, from closures that
//! borrow.
//!
//! Run with `cargo test --test m5_map`.
//!
//! The panics that some tests cause on purpose print their message among
//! the test's output. That is expected.

mod common;

use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use common::{Counted, Gate, times, within};
use runtime_parts::pool::ThreadPool;

#[test]
fn nothing_in_nothing_out() {
    within(30, "mapping no items", || {
        let pool = ThreadPool::new(2);
        let results: Vec<u32> = pool.map(Vec::<u32>::new(), |n| n + 1);
        assert_eq!(results, []);
    });
}

#[test]
fn each_item_becomes_its_result() {
    within(30, "mapping a thousand numbers", || {
        let pool = ThreadPool::new(3);
        let count = times(1000, 40) as u64;
        let squares = pool.map((0..count).collect(), |n| n * n);
        assert_eq!(squares, (0..count).map(|n| n * n).collect::<Vec<_>>());
        // Fewer items than workers is as good.
        assert_eq!(pool.map(vec![20], |n| n + 1), [21]);
        // And a result may be of another type, or of no size.
        assert_eq!(
            pool.map(vec![1, 22, 333], |n: u32| n.to_string()),
            ["1", "22", "333"]
        );
        assert_eq!(pool.map(vec![1, 2, 3], |_| ()), [(), (), ()]);
    });
}

#[test]
fn results_come_in_the_order_of_the_items_not_of_the_finishing() {
    within(30, "four items that finish last to first", || {
        let pool = ThreadPool::new(4);
        // Item 3 finishes first. Each other item waits at a gate that
        // the item after it opens when it is done.
        let gates: Vec<_> = (0..4).map(|_| Gate::shared()).collect();
        let finished = AtomicUsize::new(0);
        let results = pool.map(vec![0_usize, 1, 2, 3], |item| {
            if item < 3 {
                gates[item + 1].wait();
            }
            let place = finished.fetch_add(1, Ordering::SeqCst);
            gates[item].open();
            (item, place)
        });
        assert_eq!(
            results,
            [(0, 3), (1, 2), (2, 1), (3, 0)],
            "(item, the place in which it finished)"
        );
    });
}

#[test]
fn the_closure_the_items_and_the_results_may_borrow() {
    within(30, "mapping borrowed words", || {
        let pool = ThreadPool::new(2);
        let text = String::from("een pool verdeelt het werk over de draden");
        let lengths: HashMap<&str, usize> =
            text.split(' ').map(|word| (word, word.len())).collect();
        let longest = AtomicUsize::new(0);

        // The items borrow `text`, the closure borrows `lengths` and
        // `longest`, and the results borrow `text` again.
        let words: Vec<&str> = text.split(' ').collect();
        let firsts: Vec<(&str, usize)> = pool.map(words, |word| {
            let length = lengths[word];
            longest.fetch_max(length, Ordering::SeqCst);
            (&word[..1], length)
        });
        assert_eq!(
            firsts,
            [
                ("e", 3),
                ("p", 4),
                ("v", 8),
                ("h", 3),
                ("w", 4),
                ("o", 4),
                ("d", 2),
                ("d", 6)
            ]
        );
        assert_eq!(longest.load(Ordering::SeqCst), 8);
        // The borrows have ended: the text can be moved.
        let moved = text;
        assert_eq!(moved.len(), 41);
    });
}

#[test]
fn a_slice_is_summed_in_pieces() {
    within(30, "summing a slice in pieces", || {
        let pool = ThreadPool::new(2);
        let numbers: Vec<u64> = (1..=times(100_000, 2000) as u64).collect();
        let pieces: Vec<&[u64]> = numbers.chunks(999).collect();
        let sums = pool.map(pieces, |piece| piece.iter().sum::<u64>());
        assert_eq!(sums.len(), numbers.len().div_ceil(999));
        let n = numbers.len() as u64;
        assert_eq!(sums.iter().sum::<u64>(), n * (n + 1) / 2);
    });
}

#[test]
fn items_are_moved_in_and_dropped_once() {
    within(30, "mapping values that are not Copy", || {
        let pool = ThreadPool::new(2);
        let drops = Arc::new(AtomicUsize::new(0));
        let items: Vec<Counted> = (0..50).map(|id| Counted::new(id, &drops)).collect();
        // Half of the items are consumed by the closure and half are
        // passed through to the results.
        let results: Vec<Option<Counted>> =
            pool.map(items, |item| (item.id % 2 == 0).then_some(item));
        assert_eq!(
            drops.load(Ordering::SeqCst),
            25,
            "the odd items were dropped by the closure"
        );
        assert!(results.iter().enumerate().all(|(id, kept)| match kept {
            Some(item) => item.id == id && id % 2 == 0,
            None => id % 2 == 1,
        }));
        drop(results);
        assert_eq!(
            drops.load(Ordering::SeqCst),
            50,
            "every item was dropped exactly once"
        );

        let texts = vec![String::from("a"), String::from("bc")];
        assert_eq!(pool.map(texts, |text| text + "!"), ["a!", "bc!"]);
    });
}

#[test]
fn map_has_returned_only_when_every_call_has() {
    within(60, "many small maps", || {
        let pool = ThreadPool::new(2);
        for round in 0..times(300, 10) {
            // Each call ends by writing to a value on this stack. If
            // `map` came back before a job was finished, the count would
            // be short here, and the job would go on to write into a
            // frame that is gone.
            let ended = AtomicUsize::new(0);
            let items = 1 + round % 7;
            let echoed = pool.map((0..items).collect(), |item: usize| {
                thread::yield_now();
                ended.fetch_add(1, Ordering::SeqCst);
                item
            });
            assert_eq!(ended.load(Ordering::SeqCst), items);
            assert_eq!(echoed, (0..items).collect::<Vec<_>>());
        }
    });
}

#[test]
fn a_panic_in_the_closure_comes_back_to_the_caller() {
    within(30, "a map with a panic in it", || {
        let pool = ThreadPool::new(2);
        let processed = AtomicUsize::new(0);
        let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
            pool.map((0..10).collect(), |item: u32| {
                if item == 3 {
                    panic!("item three");
                }
                thread::yield_now();
                processed.fetch_add(1, Ordering::SeqCst);
                item
            })
        }));
        let payload = outcome.expect_err("the closure panicked, so `map` must");
        assert_eq!(
            payload.downcast_ref::<&str>(),
            Some(&"item three"),
            "the caller gets the panic of the closure itself, with its payload"
        );
        assert_eq!(
            processed.load(Ordering::SeqCst),
            9,
            "every other item is processed before `map` gives up: nothing may still be running"
        );
        assert_eq!(
            pool.panicked(),
            0,
            "a panic inside `map` is the caller's, not a lost job"
        );

        // The pool is none the worse for it.
        assert_eq!(pool.map(vec![1, 2, 3], |n| n * 2), [2, 4, 6]);
    });
}

#[test]
fn of_several_panics_the_first_item_wins() {
    within(30, "a map with two panics in it", || {
        let pool = ThreadPool::new(2);
        // Item 5 panics first in time: item 2 waits for it.
        let gate = Gate::shared();
        let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
            pool.map((0..8).collect(), |item: u32| {
                if item == 2 {
                    gate.wait();
                    panic!("{}", String::from("item two"));
                }
                if item == 5 {
                    gate.open();
                    panic!("item five");
                }
                item
            })
        }));
        let payload = outcome.expect_err("two calls panicked");
        assert_eq!(
            payload.downcast_ref::<String>().map(String::as_str),
            Some("item two"),
            "the panic of the earliest item in the list, whichever happened first"
        );
    });
}

#[test]
fn several_threads_map_on_one_pool() {
    within(30, "three threads mapping at once", || {
        let pool = ThreadPool::new(2);
        let count = times(200, 10) as u64;
        thread::scope(|scope| {
            for caller in 0..3_u64 {
                let pool = &pool;
                scope.spawn(move || {
                    let offset = caller * 1_000_000;
                    let results = pool.map((0..count).collect(), |n: u64| offset + n);
                    assert_eq!(
                        results,
                        (0..count).map(|n| offset + n).collect::<Vec<_>>(),
                        "caller {caller} got results that are not its own"
                    );
                });
            }
        });
    });
}

#[test]
fn map_and_execute_share_the_pool() {
    within(30, "a map among plain jobs", || {
        let pool = ThreadPool::new(2);
        let done = Arc::new(AtomicUsize::new(0));
        for _ in 0..20 {
            let done = Arc::clone(&done);
            pool.execute(move || {
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
        // `map` waits for its own items, not for the whole pool.
        assert_eq!(pool.map(vec![1, 2, 3], |n| n + 1), [2, 3, 4]);
        pool.wait();
        assert_eq!(done.load(Ordering::SeqCst), 20);
    });
}
