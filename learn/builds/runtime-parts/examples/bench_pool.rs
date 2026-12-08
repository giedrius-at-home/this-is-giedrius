//! What does a task cost: on a thread of its own, and in your pool? Run
//! it with
//!
//! ```text
//! cargo run --release --example bench_pool
//! cargo run --release --example bench_pool -- 200000
//! ```
//!
//! The number is how many tasks to run through each pool. Without
//! `--release` the figures mean nothing.
//!
//! A task here is almost nothing: it adds one number to a sum. So what
//! is measured is the cost of handing a task to another thread, which is
//! the cost a pool exists to lower.
//!
//! It needs milestone 4, and milestone 7 for its last line.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Instant;

use runtime_parts::pool::ThreadPool;

/// Each measurement is repeated and the best one kept.
const REPEATS: usize = 3;

/// Start a thread for each task, `at_once` of them at a time, and answer
/// the tasks run each second.
fn a_thread_each(tasks: usize, at_once: usize) -> f64 {
    let sum = Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    let mut next = 0;
    while next < tasks {
        let batch: Vec<_> = (next..tasks.min(next + at_once))
            .map(|task| {
                let sum = Arc::clone(&sum);
                thread::spawn(move || {
                    sum.fetch_add(task as u64, Ordering::Relaxed);
                })
            })
            .collect();
        next += batch.len();
        for thread in batch {
            thread.join().expect("a task does not panic");
        }
    }
    let seconds = start.elapsed().as_secs_f64();
    check(&sum, tasks);
    tasks as f64 / seconds
}

/// Run the tasks through `pool` and answer the tasks run each second.
fn through(pool: &ThreadPool, tasks: usize) -> f64 {
    let sum = Arc::new(AtomicU64::new(0));
    let start = Instant::now();
    for task in 0..tasks {
        let sum = Arc::clone(&sum);
        pool.execute(move || {
            sum.fetch_add(task as u64, Ordering::Relaxed);
        });
    }
    pool.wait();
    let seconds = start.elapsed().as_secs_f64();
    check(&sum, tasks);
    tasks as f64 / seconds
}

/// Every task ran once: the sum is 0 + 1 + … + (tasks − 1).
fn check(sum: &AtomicU64, tasks: usize) {
    let tasks = tasks as u64;
    assert_eq!(
        sum.load(Ordering::Relaxed),
        tasks * (tasks - 1) / 2,
        "a task was lost or ran twice"
    );
}

fn best(mut run: impl FnMut() -> f64) -> f64 {
    (0..REPEATS).map(|_| run()).fold(0.0, f64::max)
}

fn main() {
    let tasks = std::env::args().nth(1).map_or(100_000, |arg| {
        arg.parse::<usize>()
            .expect("the argument is a number of tasks")
    });
    let workers = thread::available_parallelism().map_or(2, usize::from);
    println!("{tasks} tasks, {workers} workers, the best of {REPEATS} runs each");

    // Starting a thread is slow enough that a twentieth of the tasks
    // gives a steady figure.
    let spawned = (tasks / 20).max(1);
    let each = best(|| a_thread_each(spawned, workers));
    println!("a thread for each task:   {each:10.0} tasks a second ({spawned} tasks)");

    let pool = ThreadPool::new(workers);
    let locked = best(|| through(&pool, tasks));
    println!("your pool, Mutex queue:   {locked:10.0} tasks a second");
    drop(pool);

    let pool = ThreadPool::lock_free(workers, 1024);
    let lock_free = best(|| through(&pool, tasks));
    println!("your pool, lock-free:     {lock_free:10.0} tasks a second");
}
