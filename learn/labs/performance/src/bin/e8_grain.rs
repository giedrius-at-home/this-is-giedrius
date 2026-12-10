//! Experiment 8: the grain-size curve of a parallel sum.
//!
//! ```text
//! cargo run --release --bin e8_grain          # 16 million items, all threads
//! cargo run --release --bin e8_grain -- 64    # 64 million items
//! ```
//!
//! One sum over the same items, handed out to the threads in tasks of
//! 1, 4, 16, … items, and last in one task for each thread.
//!
//! Lesson: false sharing and other parallel surprises.

use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::thread;

use perf_lab::{arg, bench, cores};

/// Sums `data` on `threads` threads that claim `grain` items at a time.
/// This is the function of the lesson.
fn sum(data: &[u32], threads: usize, grain: usize) -> u64 {
    let next = AtomicUsize::new(0);
    thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut total = 0u64;
                    loop {
                        // Handing out work: one atomic add for each task.
                        let start = next.fetch_add(grain, Relaxed);
                        if start >= data.len() {
                            return total;
                        }
                        let end = (start + grain).min(data.len());
                        total += data[start..end].iter().map(|x| u64::from(*x)).sum::<u64>();
                    }
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().unwrap()).sum()
    })
}

fn main() {
    let n = arg(1, 16) * 1_000_000;
    let threads = cores();
    let data: Vec<u32> = (0..n as u32).map(|i| i % 1000).collect();
    let expected: u64 = data.iter().map(|x| u64::from(*x)).sum();
    let ns_an_item = |seconds: f64| seconds * 1e9 / n as f64;

    // The baseline is the best serial program: a plain loop, no threads.
    let serial = bench(3, || {
        let data = black_box(&data);
        data.iter().map(|x| u64::from(*x)).sum::<u64>()
    });
    println!(
        "{n} items, summed by one plain loop: {:.2} ns an item",
        ns_an_item(serial.min())
    );
    println!("on {threads} threads, the best of 3 runs:");
    println!("     grain      tasks   ns an item");

    // 1, 4, 16, … and last one task for each thread.
    let whole = n.div_ceil(threads);
    let mut grains: Vec<usize> = (0..)
        .map(|k| 1 << (2 * k))
        .take_while(|g| *g < whole)
        .collect();
    grains.push(whole);
    for grain in grains {
        let runs = bench(3, || {
            assert_eq!(sum(black_box(&data), threads, grain), expected);
        });
        println!(
            "{grain:10} {:10}   {:8.2}",
            n.div_ceil(grain),
            ns_an_item(runs.min())
        );
    }
}
