//! `allreduce ring|tree [--ranks 4] [--floats 262144] [--seed 7]`
//!
//! RANKS ranks, threads of this process joined by TCP on 127.0.0.1, each
//! hold FLOATS seeded f32 values and all-reduce them (a sum) with the ring
//! or the binomial tree of `src/lib.rs`. Each rank counts the messages and
//! the bytes it sent; the program prints them beside the formulas, and
//! checks every rank's result.

use std::thread;
use training_lab::*;

fn main() {
    let args = Args::read();
    let way = args.words.first().map_or("ring", String::as_str).to_owned();
    let f: fn(&mut Mesh, &mut [f32]) = match way.as_str() {
        "ring" => ring,
        "tree" => tree,
        _ => panic!("allreduce ring|tree"),
    };
    let p: usize = args.get("ranks", 4);
    let n: usize = args.get("floats", 262_144);
    let seed: u64 = args.get("seed", 7);
    let values = |rank: usize| -> Vec<f32> {
        let mut r = Rng(seed * 1000 + rank as u64);
        (0..n).map(|_| r.unit() * 2.0 - 1.0).collect()
    };
    let out: Vec<(Vec<f32>, u64, u64)> = thread::scope(|s| {
        let hs: Vec<_> = meshes(p)
            .into_iter()
            .map(|mut m| {
                s.spawn(move || {
                    let mut v = values(m.rank);
                    f(&mut m, &mut v);
                    (v, m.messages, m.bytes)
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });

    // The same sum on one rank, in rank order, in f32.
    let mut want = values(0);
    for r in 1..p {
        for (x, y) in want.iter_mut().zip(values(r)) {
            *x += y;
        }
    }
    println!(
        "{way}: {p} ranks, {n} f32 a rank ({} bytes), seed {seed}",
        n * 4
    );
    for (r, (_, msgs, bytes)) in out.iter().enumerate() {
        let word = if *msgs == 1 { "message," } else { "messages," };
        println!("  rank {r}: sent {msgs:>2} {word:<9} {bytes:>9} bytes");
    }
    let rounds = (p as f64).log2().ceil() as usize;
    let formula = match way.as_str() {
        "ring" => format!(
            "every rank 2(P - 1) = {} messages of about n/P, 2(P - 1)·n/P = {} bytes",
            2 * (p - 1),
            2 * (p - 1) * n * 4 / p
        ),
        _ => format!(
            "rank 0 ceil(log2 P) = {rounds} messages of n, {} bytes",
            rounds * n * 4
        ),
    };
    let all: u64 = out.iter().map(|o| o.2).sum();
    println!(
        "  formula: {formula}; all ranks 2(P - 1)·n = {} bytes",
        2 * (p - 1) * n * 4
    );
    println!("  all ranks sent {all} bytes");
    let same = out.iter().all(|o| o.0 == out[0].0);
    let differ = out[0].0.iter().zip(&want).filter(|(a, b)| a != b).count();
    println!(
        "  every rank holds the same bits: {same}; sums whose bits differ from one rank's rank-order sum: {differ} of {n}, by at most {:e}",
        largest_difference(&out[0].0, &want)
    );
}
