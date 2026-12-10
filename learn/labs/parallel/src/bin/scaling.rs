//! `scaling [FILE]`: times the stencil on three plates, serial and on 1, 2,
//! 4, ... threads up to this machine's count, five runs each after one
//! warm-up, and writes every run to FILE (`scaling.csv` unless given):
//! `n,sweeps,threads,run,seconds,checksum`, with threads 0 for serial.

use std::fmt::Write as _;
use std::time::Instant;

use parallel_lab::{MAX_THREADS, checksum, solve};

/// The plates: inside one core's caches, a few MiB, and far outside.
const PLATES: [(usize, usize); 3] = [(48, 1000), (320, 400), (2048, 10)];
const RUNS: usize = 5;

fn main() {
    let file = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "scaling.csv".into());
    let cores = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MAX_THREADS);
    let mut counts = vec![0]; // 0 is the serial loop
    let mut t = 1;
    while t < cores {
        counts.push(t);
        t *= 2;
    }
    counts.push(cores);
    println!(
        "available_parallelism: {cores}; thread counts {:?} (0 = serial)",
        counts
    );

    let mut csv = String::from("n,sweeps,threads,run,seconds,checksum\n");
    for (n, sweeps) in PLATES {
        let kib = 2 * n * n * 8 / 1024;
        println!("plate {n} x {n} ({kib} KiB in two grids), {sweeps} sweeps:");
        for &threads in &counts {
            solve(n, sweeps, threads); // the warm-up, not recorded
            let mut times = Vec::new();
            for run in 1..=RUNS {
                let start = Instant::now();
                let plate = solve(n, sweeps, threads);
                let s = start.elapsed().as_secs_f64();
                let sum = checksum(&plate);
                times.push(s);
                writeln!(csv, "{n},{sweeps},{threads},{run},{s:.6},{sum}").unwrap();
            }
            times.sort_by(f64::total_cmp);
            let name = match threads {
                0 => "serial".to_string(),
                1 => "1 thread".to_string(),
                t => format!("{t} threads"),
            };
            println!(
                "  {name:10} min {:8.2} ms  median {:8.2} ms  max {:8.2} ms",
                times[0] * 1e3,
                times[RUNS / 2] * 1e3,
                times[RUNS - 1] * 1e3
            );
        }
    }
    std::fs::write(&file, csv).unwrap_or_else(|e| panic!("cannot write {file}: {e}"));
    println!("wrote {file}");
}
