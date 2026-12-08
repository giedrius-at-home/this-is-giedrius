//! Experiment 10: a strong-scaling table.
//!
//! ```text
//! cargo run --release --bin e10_scaling               # 10% of the work is serial
//! cargo run --release --bin e10_scaling -- 0          # nothing is serial
//! cargo run --release --bin e10_scaling -- 10 table   # with the columns worked out
//! ```
//!
//! A fixed amount of work: 500 000 passes of experiment 6's sum with
//! eight accumulators, over 16 KiB that stay in each core's cache. A
//! share of the passes is done by the main thread alone, and the rest is
//! split evenly over 1, 2, 4, … threads. The program prints the times.
//! Speed-up, efficiency and the Karp-Flatt fraction are yours to work
//! out; `table` prints them for checking.
//!
//! Lesson: the scaling laws (Amdahl, Gustafson, Karp and Flatt).

use std::hint::black_box;
use std::thread;

use perf_lab::sums::sum_eight;
use perf_lab::{arg, bench, cores, thread_counts};

/// The passes of one job, whatever the number of threads.
const PASSES: usize = 500_000;

/// `passes` sums over the same 4 096 values.
fn work(data: &[f32], passes: usize) -> f32 {
    let mut total = 0.0;
    for _ in 0..passes {
        total += sum_eight(black_box(data));
    }
    total
}

/// The whole job: the serial share first, on the calling thread, then
/// the rest on `threads` threads, each with an equal part.
fn job(data: &[f32], serial_percent: usize, threads: usize) -> f32 {
    let alone = PASSES * serial_percent / 100;
    let each = (PASSES - alone) / threads;
    let mut total = work(data, alone);
    total += thread::scope(|s| {
        let workers: Vec<_> = (0..threads).map(|_| s.spawn(|| work(data, each))).collect();
        workers.into_iter().map(|w| w.join().unwrap()).sum::<f32>()
    });
    total
}

fn main() {
    let serial_percent = arg(1, 10).min(100);
    let table = std::env::args().nth(2).is_some_and(|a| a == "table");
    let data: Vec<f32> = (0..4096).map(|i| (i % 8) as f32).collect();

    println!("{PASSES} passes, {serial_percent}% of them serial, the best of 5 runs");
    if table {
        println!("threads     time   speed-up   efficiency   Karp-Flatt e");
    } else {
        println!("threads     time");
    }
    let mut one = 0.0;
    for p in thread_counts(cores()) {
        let t = bench(5, || job(&data, serial_percent, p)).min();
        if p == 1 {
            one = t;
        }
        print!("{p:7}  {:5.0} ms", t * 1e3);
        if table {
            let (s, p) = (one / t, p as f64);
            print!("  {s:9.2}  {:10.0}%", 100.0 * s / p);
            if p > 1.0 {
                print!("  {:13.3}", (1.0 / s - 1.0 / p) / (1.0 - 1.0 / p));
            }
        }
        println!();
    }
}
