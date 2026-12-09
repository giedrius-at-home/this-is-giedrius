//! qsim: a statevector simulator to read in a few minutes.
//!
//! Qubit q is bit q of the index, so qubit 0 is the least significant bit,
//! and a ket is written with qubit 0 on the right. An amplitude is two
//! `f64`, 16 bytes: n qubits take 16 × 2^n bytes.
//!
//!     qsim bell [--shots N] [--seed S] [--flip]
//!     qsim ghz N [--threads T]
//!     qsim gate N Q [--threads T] [--reps R]

use std::time::Instant;

/// A complex amplitude: two `f64`, 16 bytes.
#[derive(Clone, Copy)]
struct C {
    re: f64,
    im: f64,
}

const ZERO: C = C { re: 0.0, im: 0.0 };

/// The gates of this program. H and X have real matrices.
#[derive(Clone, Copy)]
enum Gate {
    H,
    X,
    /// CNOT with this control qubit; the target is the qubit it is applied to.
    Cx(usize),
}

/// Applies `gate` to the pairs (lo[k], hi[k]); `start` is the index of lo[0].
fn pairs(lo: &mut [C], hi: &mut [C], start: usize, gate: Gate) {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    match gate {
        Gate::H => {
            for (a, b) in lo.iter_mut().zip(hi.iter_mut()) {
                let (u, v) = (*a, *b);
                *a = C {
                    re: s * (u.re + v.re),
                    im: s * (u.im + v.im),
                };
                *b = C {
                    re: s * (u.re - v.re),
                    im: s * (u.im - v.im),
                };
            }
        }
        Gate::X => lo.swap_with_slice(hi),
        Gate::Cx(c) => {
            for (k, (a, b)) in lo.iter_mut().zip(hi.iter_mut()).enumerate() {
                if (start + k) & (1 << c) != 0 {
                    std::mem::swap(a, b);
                }
            }
        }
    }
}

/// One gate on qubit `q`, split over `threads` threads (a power of two).
fn apply(state: &mut [C], q: usize, gate: Gate, threads: usize) {
    let step = 1 << q; // the stride: index i pairs with i + step
    let block = 2 * step; // a block of 2 × step amplitudes holds whole pairs
    let per = state.len() / threads; // amplitudes for each thread
    std::thread::scope(|s| {
        if per >= block {
            // Low qubits: each thread takes whole blocks.
            for (t, part) in state.chunks_mut(per).enumerate() {
                s.spawn(move || {
                    for (b, blk) in part.chunks_mut(block).enumerate() {
                        let (lo, hi) = blk.split_at_mut(step);
                        pairs(lo, hi, t * per + b * block, gate);
                    }
                });
            }
        } else {
            // High qubits: fewer blocks than threads, so the two halves of
            // each block are cut into matching pieces and dealt out.
            let each = per / 2;
            for (b, blk) in state.chunks_mut(block).enumerate() {
                let (lo, hi) = blk.split_at_mut(step);
                for (k, (l, h)) in lo.chunks_mut(each).zip(hi.chunks_mut(each)).enumerate() {
                    s.spawn(move || pairs(l, h, b * block + k * each, gate));
                }
            }
        }
    });
}

/// |0…0⟩ on n qubits, every page of it written once before any timing.
fn ground(n: usize) -> Vec<C> {
    let mut state = vec![ZERO; 1 << n];
    for a in std::hint::black_box(&mut state).iter_mut() {
        *a = ZERO;
    }
    state[0].re = 1.0;
    state
}

/// A fixed generator (SplitMix64): the same shots on every machine.
fn uniform(seed: &mut u64) -> f64 {
    *seed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *seed;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// The probability of an amplitude: its length squared.
fn prob(a: C) -> f64 {
    a.re * a.re + a.im * a.im
}

/// The peak resident memory, from Linux's /proc (VmHWM).
fn peak() -> String {
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return "not readable here (no /proc): run under /usr/bin/time -l".to_owned();
    };
    let line = status.lines().find(|l| l.starts_with("VmHWM:"));
    let kb: f64 = line
        .and_then(|l| l[6..].trim().trim_end_matches(" kB").parse().ok())
        .unwrap_or(0.0);
    format!("{kb} kB ({:.1} MiB)", kb / 1024.0)
}

/// "1 thread", "2 threads".
fn threads_word(t: usize) -> String {
    format!("{t} thread{}", if t == 1 { "" } else { "s" })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str, default: usize| -> usize {
        args.iter().position(|a| a == name).map_or(default, |i| {
            args.get(i + 1)
                .and_then(|v| v.parse().ok())
                .expect("a flag needs a whole number")
        })
    };
    let arg = |i: usize| -> usize {
        args.get(i)
            .and_then(|v| v.parse().ok())
            .expect("see the usage at the top of src/main.rs")
    };
    let threads = flag("--threads", 1);
    assert!(
        threads.is_power_of_two(),
        "--threads must be 1, 2, 4, 8, ..."
    );
    match args.first().map(String::as_str) {
        Some("bell") => {
            let (shots, mut seed) = (flag("--shots", 1000), flag("--seed", 1) as u64);
            let flip = args.iter().any(|a| a == "--flip");
            let mut state = ground(2);
            if flip {
                apply(&mut state, 1, Gate::X, 1); // X on qubit 1 first
            }
            apply(&mut state, 0, Gate::H, 1);
            apply(&mut state, 1, Gate::Cx(0), 1);
            let mut counts = [0; 4];
            for _ in 0..shots {
                let (mut u, mut i) = (uniform(&mut seed), 0);
                while i < 3 && u >= prob(state[i]) {
                    u -= prob(state[i]);
                    i += 1;
                }
                counts[i] += 1;
            }
            let name = if flip {
                "X, then H and CNOT"
            } else {
                "H and CNOT"
            };
            println!("{name}: {shots} shots from seed {}", flag("--seed", 1));
            for (i, count) in counts.iter().enumerate() {
                println!("|{i:02b}⟩  p = {:.2}  {count}", prob(state[i]));
            }
        }
        Some("ghz") => {
            let n = arg(1);
            assert!(
                n >= 1 && threads <= 1 << (n - 1),
                "n from 1, and no more threads than pairs"
            );
            println!(
                "GHZ state on {n} qubits: {} amplitudes, {} bytes",
                1usize << n,
                16usize << n
            );
            let mut state = ground(n);
            let start = Instant::now();
            apply(&mut state, 0, Gate::H, threads);
            for q in 1..n {
                apply(&mut state, q, Gate::Cx(q - 1), threads);
            }
            let secs = start.elapsed().as_secs_f64();
            let last = state.len() - 1;
            println!("amplitude of |{}⟩: {:.6}", "0".repeat(n), state[0].re);
            println!("amplitude of |{}⟩: {:.6}", "1".repeat(n), state[last].re);
            let norm: f64 = state.iter().map(|&a| prob(a)).sum();
            println!("sum of the probabilities: {norm:.12}");
            println!(
                "{n} gates on {}: {:.4} s a gate",
                threads_word(threads),
                secs / n as f64
            );
            println!("peak resident memory: {}", peak());
        }
        Some("gate") => {
            let (n, q, reps) = (arg(1), arg(2), flag("--reps", 10));
            assert!(
                q < n && threads <= 1 << (n - 1),
                "the qubit, or the threads, out of range"
            );
            let mut state = vec![
                C {
                    re: (1.0 / (1u64 << n) as f64).sqrt(),
                    im: 0.0
                };
                1 << n
            ];
            let mut times = Vec::new();
            for _ in 0..reps {
                let start = Instant::now();
                apply(&mut state, q, Gate::H, threads);
                times.push(start.elapsed().as_secs_f64());
            }
            let best = times.iter().copied().fold(f64::INFINITY, f64::min);
            let mean = times.iter().sum::<f64>() / reps as f64;
            println!(
                "H on qubit {q} of {n}, {}, {reps} runs",
                threads_word(threads)
            );
            println!("fastest {best:.4} s, mean {mean:.4} s a gate");
            println!(
                "{:.2} GB/s read and written (2 × {} bytes a gate)",
                2.0 * (16u64 << n) as f64 / best / 1e9,
                16u64 << n
            );
            println!("peak resident memory: {}", peak());
        }
        _ => eprintln!(
            "usage: qsim bell [--shots N] [--seed S] [--flip] | ghz N [--threads T] | gate N Q [--threads T] [--reps R]"
        ),
    }
}
