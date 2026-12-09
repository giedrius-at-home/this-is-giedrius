//! The measurements: for each n from 16 (or `--from`) up to MAX, the bytes
//! of the vector, and the fastest of R runs (5 by default) of an H on
//! qubit 0 and on qubit n − 1, with 1 to T threads (1 by default). Then
//! the peak resident memory of the process so far.
//!
//!     cargo run --release --example bench -- MAX [--from N] [--threads T] [--reps R]
//!
//! This bench comes with the starter and needs no changes: it stands on
//! milestones 4 and 6. Work out the bytes of MAX before you run it:
//! 16 × 2^MAX. It refuses an n whose vector does not fit, with the error
//! of `State::new`, but it cannot know what else your machine is doing.

use std::hint::black_box;
use std::time::Instant;

use statevector::{Gate, State, Threads, known, vector_bytes};

const USAGE: &str =
    "usage: cargo run --release --example bench -- MAX [--from N] [--threads T] [--reps R]";

fn flag(args: &[String], name: &str, default: usize) -> usize {
    match args.iter().position(|a| a == name) {
        None => default,
        Some(at) => args
            .get(at + 1)
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| panic!("{name} needs a whole number\n{USAGE}")),
    }
}

/// The fastest of `reps` runs of H on `target`, in seconds.
fn fastest(state: &mut State, target: usize, threads: usize, reps: usize) -> f64 {
    let threads = Threads::new(threads);
    let mut best = f64::INFINITY;
    for _ in 0..reps.max(1) {
        let start = Instant::now();
        black_box(&mut *state)
            .apply_threads(&Gate::H, target, &threads)
            .expect("a qubit of the state");
        best = best.min(start.elapsed().as_secs_f64());
    }
    best
}

/// "1.0 GiB", "16 MiB": a size in powers of 1 024.
fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = 0;
    let units = ["B", "KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    while value >= 1024.0 && unit < units.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.0} {}", units[unit])
}

/// The peak resident memory so far, from Linux's /proc (VmHWM).
fn peak() -> String {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return "not readable here (no /proc): run under /usr/bin/time -l".to_owned();
    };
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|kb| kb.trim().trim_end_matches(" kB").parse::<u64>().ok())
        .map_or("not in /proc/self/status".to_owned(), |kb| {
            format!("{kb} kB ({})", size(kb * 1024))
        })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let max: usize = args
        .first()
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("{USAGE}"));
    let from = flag(&args, "--from", 16);
    let threads = flag(&args, "--threads", 1).max(1);
    let reps = flag(&args, "--reps", 5);
    println!("qubits  bytes      threads  qubit 0 (s)  qubit n-1 (s)  n-1 / 0");
    for n in from..=max {
        let bytes = vector_bytes(n).map_or("too many".to_owned(), size);
        let mut state = match known::uniform(n) {
            Ok(state) => state,
            Err(e) => {
                println!("{n:<6}  {bytes:<9}  {e}");
                break;
            }
        };
        for t in 1..=threads {
            let low = fastest(&mut state, 0, t, reps);
            let high = fastest(&mut state, n - 1, t, reps);
            println!(
                "{n:<6}  {bytes:<9}  {t:<7}  {low:<11.6}  {high:<13.6}  {:.2}",
                high / low
            );
        }
        drop(state);
        println!("        peak resident memory so far: {}", peak());
    }
}
