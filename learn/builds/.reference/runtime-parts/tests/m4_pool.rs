//! Milestone 4: a thread pool with a queue behind a `Mutex` and a
//! `Condvar`.
//!
//! Run with `cargo test --test m4_pool`.
//!
//! A pool that is wrong tends to wait for ever, so every test runs under
//! `within`: after the time given, it fails and says what did not finish.
//! No test depends on how fast anything runs. Where a test must know that
//! jobs are running at the same moment, the jobs say so themselves and
//! then wait at a `Gate` until the test opens it.
//!
//! The panics that some tests cause on purpose print their message among
//! the test's output. That is expected.

#[macro_use]
mod common;

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::{self, ThreadId};
use std::time::Duration;

use common::{Counted, Gate, times, within};
use runtime_parts::pool::ThreadPool;

/// Wait for one message from a job, but not for ever.
fn hear<T>(from: &Receiver<T>, what: &str) -> T {
    let limit = Duration::from_secs(if cfg!(miri) { 3600 } else { 20 });
    from.recv_timeout(limit)
        .unwrap_or_else(|_| panic!("{what}"))
}

/// Put `jobs` jobs in the pool that each report their thread and then
/// wait at a gate. Answers the threads once all of them have reported,
/// which shows that `jobs` jobs were running at the same moment, and
/// then opens the gate.
fn run_together(pool: &ThreadPool, jobs: usize) -> Vec<(ThreadId, Option<String>)> {
    let gate = Gate::shared();
    let (report, reports) = mpsc::channel();
    for _ in 0..jobs {
        let (gate, report) = (Arc::clone(&gate), report.clone());
        pool.execute(move || {
            let me = thread::current();
            report
                .send((me.id(), me.name().map(str::to_owned)))
                .expect("the test is listening");
            gate.wait();
        });
    }
    let threads = (0..jobs)
        .map(|n| {
            hear(
                &reports,
                &format!(
                    "{n} of {jobs} jobs started and no more: are {jobs} workers free to run jobs at the same time? A worker must not hold the queue's lock while it runs a job"
                ),
            )
        })
        .collect();
    gate.open();
    threads
}

#[test]
#[should_panic(expected = "at least one worker")]
fn a_pool_of_no_workers_is_refused() {
    let _ = ThreadPool::new(0);
}

#[test]
fn a_pool_knows_its_size_and_can_be_shared() {
    within(30, "making three pools and dropping them", || {
        for workers in [1, 2, 5] {
            assert_eq!(ThreadPool::new(workers).workers(), workers);
        }
    });
    // Jobs are submitted through a `&ThreadPool` from any thread.
    assert_impl!(ThreadPool: Send + Sync);
}

#[test]
fn every_job_runs_exactly_once() {
    within(30, "a thousand jobs on three workers", || {
        let jobs = times(1000, 50);
        let runs: Arc<Vec<AtomicUsize>> =
            Arc::new((0..jobs).map(|_| AtomicUsize::new(0)).collect());
        let pool = ThreadPool::new(3);
        for job in 0..jobs {
            let runs = Arc::clone(&runs);
            pool.execute(move || {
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
    });
}

#[test]
fn jobs_run_on_the_workers_and_the_workers_have_names() {
    within(30, "four jobs on four workers", || {
        let pool = ThreadPool::new(4);
        let threads = run_together(&pool, 4);
        let ids: BTreeSet<String> = threads.iter().map(|(id, _)| format!("{id:?}")).collect();
        assert_eq!(
            ids.len(),
            4,
            "four jobs at the same moment are on four threads"
        );
        assert!(
            threads.iter().all(|(id, _)| *id != thread::current().id()),
            "a job ran on the thread that submitted it"
        );
        let names: BTreeSet<Option<String>> = threads.into_iter().map(|(_, name)| name).collect();
        let expected: BTreeSet<Option<String>> =
            (0..4).map(|n| Some(format!("worker-{n}"))).collect();
        assert_eq!(names, expected);
        pool.wait();
    });
}

#[test]
fn no_more_jobs_run_at_once_than_there_are_workers() {
    within(30, "sixty jobs on two workers", || {
        let pool = ThreadPool::new(2);
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        for _ in 0..times(60, 10) {
            let (running, most) = (Arc::clone(&running), Arc::clone(&most));
            pool.execute(move || {
                let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                most.fetch_max(now, Ordering::SeqCst);
                thread::yield_now();
                running.fetch_sub(1, Ordering::SeqCst);
            });
        }
        pool.wait();
        assert!(
            most.load(Ordering::SeqCst) <= 2,
            "more jobs ran at once than the pool has workers"
        );
        assert_eq!(running.load(Ordering::SeqCst), 0);
    });
}

#[test]
fn wait_returns_when_the_last_job_has_finished_not_when_the_queue_is_empty() {
    within(30, "waiting for slow jobs, twice", || {
        let pool = ThreadPool::new(2);
        let done = Arc::new(AtomicUsize::new(0));
        for round in 1..=2 {
            for _ in 0..4 {
                let done = Arc::clone(&done);
                pool.execute(move || {
                    // Long enough that the queue is empty well before
                    // the job ends.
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
        // Two jobs that are both running, so that the queue is empty
        // before `wait` is even called.
        let (started, starts) = mpsc::channel();
        for _ in 0..2 {
            let (done, started) = (Arc::clone(&done), started.clone());
            pool.execute(move || {
                started.send(()).expect("the test is listening");
                thread::sleep(Duration::from_millis(40));
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
        hear(&starts, "the first of two jobs did not start");
        hear(&starts, "the second of two jobs did not start");
        pool.wait();
        assert_eq!(
            done.load(Ordering::SeqCst),
            10,
            "`wait` returned with an empty queue and two jobs still running"
        );
        // Nothing to wait for: it returns at once, any number of times.
        pool.wait();
        pool.wait();
    });
}

#[test]
fn several_threads_can_wait_at_once() {
    within(30, "three threads waiting for one pool", || {
        let pool = ThreadPool::new(2);
        let gate = Gate::shared();
        let done = AtomicUsize::new(0);
        for _ in 0..6 {
            let gate = Arc::clone(&gate);
            pool.execute(move || gate.wait());
        }
        thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    pool.wait();
                    done.fetch_add(1, Ordering::SeqCst);
                });
            }
            // All six jobs wait at the gate, so nobody can be done yet.
            gate.open();
        });
        assert_eq!(done.load(Ordering::SeqCst), 3, "every waiter was woken");
    });
}

#[test]
fn dropping_the_pool_finishes_the_queued_jobs_first() {
    within(30, "dropping a pool with a full queue", || {
        let pool = ThreadPool::new(1);
        let gate = Gate::shared();
        let done = Arc::new(AtomicUsize::new(0));
        let order = Arc::new(Mutex::new(Vec::new()));
        // The one worker waits at the gate in the first job, so the
        // other fifty are certainly still queued when the pool is
        // dropped.
        {
            let gate = Arc::clone(&gate);
            pool.execute(move || gate.wait());
        }
        for job in 0..50 {
            let (done, order) = (Arc::clone(&done), Arc::clone(&order));
            pool.execute(move || {
                order.lock().unwrap().push(job);
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
        gate.open();
        drop(pool);
        assert_eq!(
            done.load(Ordering::SeqCst),
            50,
            "`drop` returned before the queued jobs had run"
        );
        // One worker and one queue: first in, first out.
        assert_eq!(*order.lock().unwrap(), (0..50).collect::<Vec<_>>());
    });
}

/// The workers that have ended, counted by a destructor that runs when a
/// thread exits. Only the test below uses it.
static ENDED: AtomicUsize = AtomicUsize::new(0);

struct CountsTheEnd;

impl Drop for CountsTheEnd {
    fn drop(&mut self) {
        ENDED.fetch_add(1, Ordering::SeqCst);
    }
}

thread_local! {
    static AT_THE_END: CountsTheEnd = const { CountsTheEnd };
}

#[test]
fn dropping_the_pool_joins_its_workers() {
    within(30, "dropping a pool of three", || {
        let pool = ThreadPool::new(3);
        // Three jobs at the same moment: each worker has one, and each
        // touches its thread-local value, which is dropped when the
        // thread ends.
        let gate = Gate::shared();
        let (report, reports) = mpsc::channel();
        for _ in 0..3 {
            let (gate, report) = (Arc::clone(&gate), report.clone());
            pool.execute(move || {
                AT_THE_END.with(|_| ());
                report.send(()).expect("the test is listening");
                gate.wait();
            });
        }
        for _ in 0..3 {
            hear(&reports, "three workers did not each take a job");
        }
        gate.open();
        assert_eq!(ENDED.load(Ordering::SeqCst), 0, "no worker has ended yet");
        drop(pool);
        assert_eq!(
            ENDED.load(Ordering::SeqCst),
            3,
            "when `drop` returns, every worker thread has ended: join them, do not just tell them to stop"
        );
    });
}

#[test]
fn a_job_is_dropped_once_whether_it_returns_or_panics() {
    within(30, "jobs that own values", || {
        let drops = Arc::new(AtomicUsize::new(0));
        let pool = ThreadPool::new(2);
        for id in 0..20 {
            let owned = Counted::new(id, &drops);
            pool.execute(move || {
                assert!(
                    !owned.id.is_multiple_of(5),
                    "job {} panics on purpose",
                    owned.id
                );
            });
        }
        pool.wait();
        assert_eq!(
            drops.load(Ordering::SeqCst),
            20,
            "what a job owns is dropped when the job ends"
        );
        assert_eq!(pool.panicked(), 4);
        drop(pool);
        assert_eq!(drops.load(Ordering::SeqCst), 20);
    });
}

#[test]
fn a_panicking_job_is_counted_and_costs_no_worker() {
    within(30, "panicking jobs among others", || {
        let pool = ThreadPool::new(2);
        assert_eq!(pool.panicked(), 0);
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
        // `wait` must return although five jobs never reached their end.
        pool.wait();
        assert_eq!(done.load(Ordering::SeqCst), 35);
        assert_eq!(pool.panicked(), 5);

        // Both workers are still there: two jobs run at the same moment.
        let threads = run_together(&pool, 2);
        assert_ne!(threads[0].0, threads[1].0);
        pool.wait();
        assert_eq!(pool.panicked(), 5);
    });
}

/// Panics when it is dropped.
struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("the value a job panicked with panics on purpose as it is dropped");
    }
}

#[test]
fn a_panic_whose_value_panics_when_dropped_costs_no_worker() {
    within(30, "a job after one that panicked with a bomb", || {
        // One worker: if the bomb takes it, nothing runs the second job
        // and `wait` never returns.
        let pool = ThreadPool::new(1);
        let done = Arc::new(AtomicUsize::new(0));
        pool.execute(|| std::panic::panic_any(Bomb));
        let after = Arc::clone(&done);
        pool.execute(move || {
            after.fetch_add(1, Ordering::SeqCst);
        });
        pool.wait();
        assert_eq!(done.load(Ordering::SeqCst), 1);
        assert_eq!(pool.panicked(), 1);
    });
}

#[test]
fn jobs_are_submitted_from_several_threads_at_once() {
    within(30, "four threads submitting to one pool", || {
        let pool = ThreadPool::new(2);
        let sum = Arc::new(AtomicUsize::new(0));
        let each = times(250, 20);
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

#[test]
fn a_job_can_submit_more_jobs_and_wait_counts_them() {
    within(30, "jobs that submit jobs", || {
        let pool = Arc::new(ThreadPool::new(2));
        let done = Arc::new(AtomicUsize::new(0));
        for _ in 0..10 {
            // A job reaches the pool through a `Weak`, so that the test
            // keeps the only lasting handle and drops the pool itself.
            let (inside, done) = (Arc::downgrade(&pool), Arc::clone(&done));
            pool.execute(move || {
                for _ in 0..10 {
                    let done = Arc::clone(&done);
                    inside
                        .upgrade()
                        .expect("the pool is alive")
                        .execute(move || {
                            thread::yield_now();
                            done.fetch_add(1, Ordering::SeqCst);
                        });
                }
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
        // A job is counted from the moment it is submitted, so the pool
        // is never idle between a job and the jobs it submits.
        pool.wait();
        assert_eq!(done.load(Ordering::SeqCst), 110);
    });
}

#[test]
fn an_idle_pool_can_be_dropped_and_another_made() {
    within(30, "making and dropping forty pools", || {
        for round in 0..times(40, 4) {
            let pool = ThreadPool::new(2);
            if round % 2 == 0 {
                let (report, reports) = mpsc::channel();
                pool.execute(move || report.send(round).expect("the test is listening"));
                assert_eq!(hear(&reports, "the job did not run"), round);
            }
            // The workers are asleep, or about to be: shutting down must
            // wake them either way.
        }
    });
}
