//! `race WAY THREADS [RUNS]`: THREADS threads each add one to a counter a
//! million times, RUNS times (10 unless given). WAY is how they add:
//!
//! - `loadstore`: one shared `AtomicU64`, read with `load`, then `store`d
//!   back plus one: two atomic steps with a gap between them;
//! - `fetchadd`: the same atomic, with `fetch_add(1)`: one step;
//! - `private`: a plain `u64` of each thread's own, the totals added after
//!   the threads are joined.

use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::thread;
use std::time::Instant;

use parallel_lab::{MAX_THREADS, number};

const N: u64 = 1_000_000;

fn count(way: &str, threads: usize) -> u64 {
    let shared = AtomicU64::new(0);
    match way {
        "loadstore" => thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    for _ in 0..N {
                        let v = shared.load(Relaxed);
                        shared.store(v + 1, Relaxed);
                    }
                });
            }
        }),
        "fetchadd" => thread::scope(|s| {
            for _ in 0..threads {
                s.spawn(|| {
                    for _ in 0..N {
                        shared.fetch_add(1, Relaxed);
                    }
                });
            }
        }),
        _ => {
            // Each thread counts in its own variable; black_box keeps the
            // compiler from replacing the loop by one addition of N.
            let total = thread::scope(|s| {
                let handles: Vec<_> = (0..threads)
                    .map(|_| {
                        s.spawn(|| {
                            let mut mine = 0u64;
                            for _ in 0..N {
                                mine = black_box(mine + 1);
                            }
                            mine
                        })
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap()).sum()
            });
            shared.store(total, Relaxed);
        }
    }
    shared.load(Relaxed)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let way = args.get(1).map(String::as_str).unwrap_or("");
    let parsed = number(args.get(2), "THREADS").and_then(|t| {
        let runs = match args.get(3) {
            Some(_) => number(args.get(3), "RUNS")?,
            None => 10,
        };
        Ok((t, runs))
    });
    let (threads, runs) = match parsed {
        Ok(v) if ["loadstore", "fetchadd", "private"].contains(&way) => v,
        Ok(_) => return usage("WAY must be loadstore, fetchadd or private"),
        Err(e) => return usage(&e),
    };
    if !(1..=MAX_THREADS).contains(&threads) || runs == 0 {
        return usage(&format!("THREADS from 1 to {MAX_THREADS}, RUNS at least 1"));
    }
    let want = N * threads as u64;
    let mut wrong = 0;
    for run in 1..=runs {
        let start = Instant::now();
        let got = count(way, threads);
        let ms = start.elapsed().as_secs_f64() * 1e3;
        if got != want {
            wrong += 1;
        }
        println!(
            "run {run:2}: {way} on {threads} threads: {got} of {want}, lost {} ({ms:.1} ms)",
            want - got
        );
    }
    println!("{wrong} of {runs} runs lost updates");
}

fn usage(why: &str) {
    eprintln!("race: {why}\nusage: race loadstore|fetchadd|private THREADS [RUNS]");
    std::process::exit(2);
}
