//! Milestone 7: a bounded queue for many producers and many consumers,
//! with atomics and no lock, and the thread pool run on it.
//!
//! Run with `cargo test --test m7_mpmc`.
//!
//! As in milestone 6, these tests can show that the queue is wrong and
//! cannot show that it is right. Run them under Miri and ThreadSanitizer
//! as the README says before you call the milestone done.

#[macro_use]
mod common;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use common::{Counted, Gate, times, within};
use runtime_parts::pool::ThreadPool;
use runtime_parts::queue::Mpmc;

// The queue on one thread. A compare-and-exchange loop that is wrong can
// go round for ever, so these too run under `within`.

#[test]
#[should_panic(expected = "at least one value")]
fn a_queue_of_no_capacity_is_refused() {
    let _ = Mpmc::<u8>::new(0);
}

#[test]
fn the_capacity_is_a_power_of_two_and_two_at_the_least() {
    for (asked, given) in [
        (1, 2),
        (2, 2),
        (3, 4),
        (4, 4),
        (5, 8),
        (100, 128),
        (1024, 1024),
    ] {
        assert_eq!(
            Mpmc::<u32>::new(asked).capacity(),
            given,
            "a queue asked to hold {asked}"
        );
    }
}

#[test]
fn values_come_out_in_the_order_they_went_in() {
    within(20, "pushing and popping four values", || {
        let queue = Mpmc::new(8);
        assert_eq!(queue.pop(), None);
        assert!(queue.is_empty());
        for value in ["een", "twee", "drie"] {
            assert_eq!(queue.push(value.to_owned()), Ok(()));
        }
        assert_eq!(queue.len(), 3);
        assert_eq!(queue.pop().as_deref(), Some("een"));
        assert_eq!(queue.push("vier".to_owned()), Ok(()));
        assert_eq!(queue.pop().as_deref(), Some("twee"));
        assert_eq!(queue.pop().as_deref(), Some("drie"));
        assert_eq!(queue.pop().as_deref(), Some("vier"));
        assert_eq!(queue.pop(), None);
        assert_eq!(queue.pop(), None, "an empty queue stays empty");
        assert_eq!(queue.len(), 0);
    });
}

#[test]
fn a_queue_holds_exactly_its_capacity_and_gives_the_rest_back() {
    within(20, "pushing to a full queue", || {
        let queue = Mpmc::new(4);
        for value in 0..4 {
            assert_eq!(queue.push(value), Ok(()));
        }
        assert_eq!(queue.len(), 4);
        assert_eq!(queue.push(4), Err(4), "the fifth does not fit");
        assert_eq!(queue.push(5), Err(5), "and a refused push changes nothing");
        assert_eq!(queue.len(), 4);
        assert_eq!(queue.pop(), Some(0));
        assert_eq!(queue.push(6), Ok(()), "one out, one in");
        assert_eq!(queue.push(7), Err(7));
        assert_eq!(
            std::iter::from_fn(|| queue.pop()).collect::<Vec<_>>(),
            [1, 2, 3, 6]
        );

        let texts = Mpmc::new(2);
        assert!(texts.push(String::from("a")).is_ok() && texts.push(String::from("b")).is_ok());
        assert_eq!(
            texts.push(String::from("past niet")),
            Err(String::from("past niet"))
        );
    });
}

#[test]
fn a_queue_asked_for_one_slot_does_not_lose_a_value() {
    within(20, "three pushes to a queue asked for one slot", || {
        // With turns that count as Vyukov's do, a queue of one slot cannot
        // tell "holds a value" from "free for the next lap", and a push
        // would write over a value nobody has taken. Hence two slots.
        let queue = Mpmc::new(1);
        assert_eq!(queue.push('a'), Ok(()));
        assert_eq!(queue.push('b'), Ok(()));
        assert_eq!(queue.push('c'), Err('c'));
        assert_eq!(
            queue.pop(),
            Some('a'),
            "the first value must still be there"
        );
        assert_eq!(queue.pop(), Some('b'));
        assert_eq!(queue.pop(), None);
    });
}

#[test]
fn the_queue_goes_round_many_times() {
    within(20, "going round a queue on one thread", || {
        for capacity in [2, 8] {
            let queue = Mpmc::new(capacity);
            let mut next_in = 0_u32;
            let mut next_out = 0_u32;
            for round in 0..times(10_000, 200) {
                for _ in 0..1 + round % (capacity + 1) {
                    if queue.push(next_in).is_ok() {
                        next_in += 1;
                    }
                }
                assert!(queue.len() <= capacity);
                for _ in 0..1 + (round / 3) % (capacity + 1) {
                    if let Some(value) = queue.pop() {
                        assert_eq!(
                            value, next_out,
                            "a value was lost, repeated or out of order"
                        );
                        next_out += 1;
                    }
                }
                assert_eq!(queue.len() as u32, next_in - next_out);
            }
            assert!(next_in > 100, "the queue went round many times");
            while let Some(value) = queue.pop() {
                assert_eq!(value, next_out);
                next_out += 1;
            }
            assert_eq!(next_in, next_out);
        }
    });
}

#[test]
fn what_is_left_in_the_queue_is_dropped_with_it() {
    within(20, "dropping a queue that holds values", || {
        let drops = Arc::new(AtomicUsize::new(0));
        let queue = Mpmc::new(4);
        // One and a half times round, so that what is left lies across the
        // end of the slots.
        for id in 0..6 {
            assert!(queue.push(Counted::new(id, &drops)).is_ok());
            if id < 3 {
                assert_eq!(queue.pop().map(|value| value.id), Some(id));
            }
        }
        assert_eq!(drops.load(Ordering::SeqCst), 3);
        assert_eq!(queue.len(), 3);
        drop(queue);
        assert_eq!(
            drops.load(Ordering::SeqCst),
            6,
            "the three left behind are dropped, each once"
        );

        let emptied = Mpmc::new(2);
        for id in 6..12 {
            assert!(emptied.push(Counted::new(id, &drops)).is_ok());
            drop(emptied.pop());
        }
        drop(emptied);
        assert_eq!(drops.load(Ordering::SeqCst), 12);
    });
}

#[test]
fn the_queue_is_shared_when_its_values_can_be_sent() {
    // Like a channel: values are moved through it, so `T: Send` makes
    // the queue both `Send` and `Sync`, and `T: Sync` is not asked for.
    assert_impl!(Mpmc<u64>: Send + Sync);
    assert_impl!(Mpmc<Cell<u8>>: Send + Sync);
    assert_impl!(Mpmc<Box<dyn FnOnce() + Send>>: Send + Sync);
    // If one of these lines stops compiling with "type annotations
    // needed", an `unsafe impl` of yours has no `T: Send` bound, and an
    // `Rc` could be handed to another thread through the queue.
    assert_not_impl!(Mpmc<Rc<u8>>: Send);
    assert_not_impl!(Mpmc<Rc<u8>>: Sync);
}

// Many threads.

/// `producers` threads each push `each` values through a queue of
/// `capacity` slots to `consumers` threads. A value says who made it and
/// which of that producer's values it is. Every value must arrive once,
/// and each consumer must see the values of any one producer in the
/// order that producer pushed them.
fn exchange(producers: usize, consumers: usize, capacity: usize, each: usize) {
    let queue = Mpmc::<(usize, usize, [usize; 2])>::new(capacity);
    let total = producers * each;
    let taken = AtomicUsize::new(0);
    let seen: Vec<Vec<AtomicUsize>> = (0..producers)
        .map(|_| (0..each).map(|_| AtomicUsize::new(0)).collect())
        .collect();

    thread::scope(|scope| {
        for producer in 0..producers {
            let queue = &queue;
            scope.spawn(move || {
                for n in 0..each {
                    // The two words at the end repeat the first two in
                    // another form: a value read before it was written
                    // in full does not add up.
                    let mut value = (producer, n, [!producer, !n]);
                    while let Err(back) = queue.push(value) {
                        value = back;
                        thread::yield_now();
                    }
                }
            });
        }
        for _ in 0..consumers {
            let (queue, taken, seen) = (&queue, &taken, &seen);
            scope.spawn(move || {
                let mut last = vec![None::<usize>; producers];
                while taken.load(Ordering::SeqCst) < total {
                    let Some((producer, n, check)) = queue.pop() else {
                        thread::yield_now();
                        continue;
                    };
                    taken.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(check, [!producer, !n], "a value arrived torn");
                    assert!(producer < producers && n < each, "a value that nobody pushed");
                    seen[producer][n].fetch_add(1, Ordering::SeqCst);
                    assert!(
                        last[producer].is_none_or(|before| before < n),
                        "value {n} of producer {producer} came out after value {:?}: not first in, first out",
                        last[producer]
                    );
                    last[producer] = Some(n);
                }
            });
        }
    });

    for (producer, values) in seen.iter().enumerate() {
        for (n, count) in values.iter().enumerate() {
            assert_eq!(
                count.load(Ordering::SeqCst),
                1,
                "value {n} of producer {producer} arrived this many times"
            );
        }
    }
    assert_eq!(queue.pop(), None);
    assert_eq!(queue.len(), 0);
}

#[test]
fn two_producers_and_two_consumers_lose_and_repeat_nothing() {
    within(60, "2 producers and 2 consumers on 64 slots", || {
        exchange(2, 2, 64, times(50_000, 150));
    });
}

#[test]
fn a_queue_of_two_slots_is_always_full_or_empty_and_still_right() {
    within(60, "2 producers and 2 consumers on 2 slots", || {
        exchange(2, 2, 2, times(10_000, 100));
    });
}

#[test]
fn four_producers_feed_one_consumer() {
    within(60, "4 producers and 1 consumer", || {
        exchange(4, 1, 16, times(20_000, 80));
    });
}

#[test]
fn one_producer_feeds_four_consumers() {
    within(60, "1 producer and 4 consumers", || {
        exchange(1, 4, 16, times(40_000, 150));
    });
}

#[test]
fn values_that_own_memory_are_freed_once() {
    within(60, "boxed values through the queue", || {
        let each = times(10_000, 60);
        let drops = Arc::new(AtomicUsize::new(0));
        let queue = Mpmc::<(Box<usize>, Counted)>::new(8);
        let taken = AtomicUsize::new(0);
        // The consumers stop five values short: those stay in the queue.
        let wanted = 3 * each - 5;
        thread::scope(|scope| {
            for producer in 0..3 {
                let (queue, drops) = (&queue, &drops);
                scope.spawn(move || {
                    for n in 0..each {
                        let id = producer * each + n;
                        let mut value = (Box::new(id), Counted::new(id, drops));
                        while let Err(back) = queue.push(value) {
                            value = back;
                            thread::yield_now();
                        }
                    }
                });
            }
            for _ in 0..2 {
                let (queue, taken) = (&queue, &taken);
                scope.spawn(move || {
                    loop {
                        // Claim the right to take one more value.
                        if taken.fetch_add(1, Ordering::SeqCst) >= wanted {
                            break;
                        }
                        let (boxed, counted) = loop {
                            match queue.pop() {
                                Some(value) => break value,
                                None => thread::yield_now(),
                            }
                        };
                        assert_eq!(*boxed, counted.id);
                    }
                });
            }
        });
        assert_eq!(drops.load(Ordering::SeqCst), wanted);
        assert_eq!(queue.len(), 5);
        // Three more are taken here, and two are left to the queue.
        for _ in 0..3 {
            let (boxed, counted) = queue.pop().expect("five values are left");
            assert_eq!(*boxed, counted.id);
        }
        assert_eq!(drops.load(Ordering::SeqCst), wanted + 3);
        drop(queue);
        assert_eq!(
            drops.load(Ordering::SeqCst),
            3 * each,
            "a value was freed twice or never"
        );
    });
}

// The pool on the queue.

/// Wait for one message from a job, but not for ever.
fn hear<T>(from: &mpsc::Receiver<T>, what: &str) -> T {
    let limit = Duration::from_secs(if cfg!(miri) { 3600 } else { 20 });
    from.recv_timeout(limit)
        .unwrap_or_else(|_| panic!("{what}"))
}

#[test]
#[should_panic(expected = "at least one worker")]
fn a_lock_free_pool_of_no_workers_is_refused() {
    let _ = ThreadPool::lock_free(0, 8);
}

#[test]
fn the_pool_runs_every_job_once_through_a_small_queue() {
    within(60, "a thousand jobs through a queue of 4", || {
        // Far more jobs than the queue holds: `execute` has to wait for
        // room, and must neither drop a job nor run it itself.
        let jobs = times(1000, 40);
        let runs: Arc<Vec<AtomicUsize>> =
            Arc::new((0..jobs).map(|_| AtomicUsize::new(0)).collect());
        let on_the_caller = Arc::new(AtomicUsize::new(0));
        let caller = thread::current().id();
        let pool = ThreadPool::lock_free(3, 4);
        assert_eq!(pool.workers(), 3);
        for job in 0..jobs {
            let (runs, on_the_caller) = (Arc::clone(&runs), Arc::clone(&on_the_caller));
            pool.execute(move || {
                if thread::current().id() == caller {
                    on_the_caller.fetch_add(1, Ordering::SeqCst);
                }
                runs[job].fetch_add(1, Ordering::SeqCst);
            });
        }
        pool.wait();
        for (job, count) in runs.iter().enumerate() {
            assert_eq!(
                count.load(Ordering::SeqCst),
                1,
                "job {job} ran this many times"
            );
        }
        assert_eq!(
            on_the_caller.load(Ordering::SeqCst),
            0,
            "a job ran on the thread that submitted it"
        );
    });
}

#[test]
fn the_workers_of_the_lock_free_pool_run_at_the_same_time_and_have_names() {
    within(30, "three jobs on three workers", || {
        let pool = ThreadPool::lock_free(3, 8);
        let gate = Gate::shared();
        let (report, reports) = mpsc::channel();
        for _ in 0..3 {
            let (gate, report) = (Arc::clone(&gate), report.clone());
            pool.execute(move || {
                report
                    .send(thread::current().name().map(str::to_owned))
                    .expect("the test is listening");
                gate.wait();
            });
        }
        let names: BTreeSet<Option<String>> = (0..3)
            .map(|n| hear(&reports, &format!("{n} of 3 jobs started and no more")))
            .collect();
        gate.open();
        let expected: BTreeSet<Option<String>> =
            (0..3).map(|n| Some(format!("worker-{n}"))).collect();
        assert_eq!(names, expected);
        pool.wait();
    });
}

#[test]
fn a_worker_that_went_to_sleep_wakes_for_the_next_job() {
    within(60, "jobs handed to a sleeping pool one at a time", || {
        let pool = ThreadPool::lock_free(2, 8);
        let (report, reports) = mpsc::channel();
        // One job, then wait for it: after each, both workers find the
        // queue empty and go to sleep, or are just about to. The next
        // job must wake one of them either way. A wake-up that is lost
        // leaves the job in the queue and this test waiting.
        //
        // This finds a pool that loses wake-ups often. One that loses
        // them only when a push lands in the few instructions between a
        // worker's last look and its sleep will pass here for years: that
        // one is closed by the argument you write beside the code, not
        // by a test.
        for round in 0..times(3000, 30) {
            let report = report.clone();
            pool.execute(move || report.send(round).expect("the test is listening"));
            let heard = hear(
                &reports,
                "a job was queued and no worker woke up for it: the wake-up was lost",
            );
            assert_eq!(heard, round);
        }
    });
}

#[test]
fn wait_and_drop_do_for_the_lock_free_pool_what_they_do_for_the_other() {
    within(60, "waiting for and dropping a lock-free pool", || {
        let done = Arc::new(AtomicUsize::new(0));
        let pool = ThreadPool::lock_free(2, 16);
        for round in 1..=2 {
            for _ in 0..4 {
                let done = Arc::clone(&done);
                pool.execute(move || {
                    thread::sleep(Duration::from_millis(15));
                    done.fetch_add(1, Ordering::SeqCst);
                });
            }
            pool.wait();
            assert_eq!(
                done.load(Ordering::SeqCst),
                4 * round,
                "`wait` returned while jobs were still running"
            );
        }
        pool.wait();

        // One worker at a gate and a full queue behind it: dropping the
        // pool finishes all of it, in order.
        let pool = ThreadPool::lock_free(1, 64);
        let gate = Gate::shared();
        let order = Arc::new(Mutex::new(Vec::new()));
        {
            let gate = Arc::clone(&gate);
            pool.execute(move || gate.wait());
        }
        for job in 0..50 {
            let order = Arc::clone(&order);
            pool.execute(move || order.lock().unwrap().push(job));
        }
        gate.open();
        drop(pool);
        assert_eq!(*order.lock().unwrap(), (0..50).collect::<Vec<_>>());

        // And idle pools shut down, asleep or not.
        for _ in 0..times(20, 3) {
            drop(ThreadPool::lock_free(2, 4));
        }
    });
}

#[test]
fn panics_and_map_work_on_the_lock_free_pool() {
    within(60, "panics and map on a lock-free pool", || {
        let pool = ThreadPool::lock_free(2, 4);
        let done = Arc::new(AtomicUsize::new(0));
        for job in 0..40 {
            let done = Arc::clone(&done);
            pool.execute(move || {
                if job % 8 == 3 {
                    panic!("job {job} panics on purpose");
                }
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
        pool.wait();
        assert_eq!((done.load(Ordering::SeqCst), pool.panicked()), (35, 5));

        // `map` with more items than the queue has slots, borrowing.
        let numbers: Vec<u64> = (1..=times(5000, 200) as u64).collect();
        let pieces: Vec<&[u64]> = numbers.chunks(50).collect();
        let sums = pool.map(pieces, |piece| piece.iter().sum::<u64>());
        let n = numbers.len() as u64;
        assert_eq!(sums.iter().sum::<u64>(), n * (n + 1) / 2);
        assert_eq!(sums[0], 50 * 51 / 2);
        assert_eq!(pool.panicked(), 5);
    });
}

#[test]
fn several_threads_submit_to_the_lock_free_pool() {
    within(60, "four threads submitting through a queue of 8", || {
        let pool = ThreadPool::lock_free(2, 8);
        let sum = Arc::new(AtomicUsize::new(0));
        let each = times(500, 20);
        thread::scope(|scope| {
            for submitter in 0..4 {
                let (pool, sum) = (&pool, &sum);
                scope.spawn(move || {
                    for job in 0..each {
                        let sum = Arc::clone(sum);
                        pool.execute(move || {
                            sum.fetch_add(submitter * each + job, Ordering::SeqCst);
                        });
                    }
                });
            }
        });
        pool.wait();
        let jobs = 4 * each;
        assert_eq!(sum.load(Ordering::SeqCst), jobs * (jobs - 1) / 2);
    });
}
