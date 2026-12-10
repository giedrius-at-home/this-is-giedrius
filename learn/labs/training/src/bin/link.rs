//! `link [--ranks 2] [--batch 512] [--steps 60] [--delay-per-mb 0]`
//!
//! Data-parallel training over a simulated link. First one rank trains on
//! the whole batch; then RANKS ranks (threads joined by TCP on 127.0.0.1)
//! each take batch/RANKS tickets and all-reduce their gradients with the
//! ring. Before each message a rank sleeps `--delay-per-mb` ms for every
//! million bytes in it: 8 stands for gigabit Ethernet at its line rate
//! (125 million bytes a second). The first 10 steps are thrown away. Rank
//! 0 also reports the bytes it counted a step, the delay those bytes ask
//! for (bytes × delay) and the time its sleeps really took.

use std::sync::Barrier;
use std::thread;
use std::time::{Duration, Instant};
use training_lab::*;

const KEPT_FROM: usize = 10;

/// Mean ms a step of computing (forward, loss, backward), of waiting for
/// the slowest rank, and of the all-reduce, for one rank of `m`'s group
/// (or alone, without a mesh); then the bytes it sent a step and the ms a
/// step it slept. The ranks are threads, so a `Barrier` can line them up
/// before the all-reduce: the wait is timed apart from it.
fn train(
    mut m: Option<Mesh>,
    all: Option<&Barrier>,
    size: usize,
    steps: usize,
    t: &[f32],
) -> ([f64; 3], u64, f64) {
    let (rank, ranks) = m.as_ref().map_or((0, 1), |m| (m.rank, m.size));
    let mut w = init(1);
    let mut g = vec![0.0; PARAMS];
    let mut ms = [0.0; 3];
    let (mut bytes, mut slept) = (0, Duration::ZERO);
    for k in 0..steps {
        if k == KEPT_FROM {
            (bytes, slept) = m
                .as_ref()
                .map_or((0, Duration::ZERO), |m| (m.bytes, m.slept));
        }
        let ids: Vec<u64> = (0..size)
            .map(|i| (k * size * ranks + i * ranks + rank) as u64)
            .collect();
        let b = batch(&ids, t); // made before the clock starts: no loader here
        let start = Instant::now();
        gradient(&w, &b, &mut g);
        let mid = Instant::now();
        if let Some(all) = all {
            all.wait();
        }
        let lined = Instant::now();
        if let Some(m) = m.as_mut() {
            for v in g.iter_mut() {
                *v /= ranks as f32;
            }
            ring(m, &mut g);
        }
        let end = Instant::now();
        sgd(&mut w, &g, 0.5);
        if k >= KEPT_FROM {
            for (sum, d) in ms.iter_mut().zip([mid - start, lined - mid, end - lined]) {
                *sum += d.as_secs_f64() * 1e3 / (steps - KEPT_FROM) as f64;
            }
        }
    }
    let kept = (steps - KEPT_FROM) as u64;
    match m {
        Some(m) => (
            ms,
            (m.bytes - bytes) / kept,
            (m.slept - slept).as_secs_f64() * 1e3 / kept as f64,
        ),
        None => (ms, 0, 0.0),
    }
}

fn main() {
    let args = Args::read();
    let ranks: usize = args.get("ranks", 2);
    let global: usize = args.get("batch", 512);
    let steps: usize = args.get("steps", 60);
    let delay: f64 = args.get("delay-per-mb", 0.0);
    let t = teacher();

    let ([alone, _, _], _, _) = train(None, None, global, steps, &t);
    let per_rank = global / ranks;
    let all = Barrier::new(ranks);
    let out: Vec<([f64; 3], u64, f64)> = thread::scope(|s| {
        let hs: Vec<_> = meshes(ranks)
            .into_iter()
            .map(|mut m| {
                m.delay_per_mb = delay;
                let (t, all) = (&t, &all);
                s.spawn(move || train(Some(m), Some(all), per_rank, steps, t))
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let ([compute, wait, comm], bytes, slept) = out[0];
    let step = compute + wait + comm;
    println!(
        "{PARAMS} parameters, {} bytes of f32 gradient; batch {global}; delay {delay} ms a million bytes",
        PARAMS * 4
    );
    println!("1 rank, batch {global}: {alone:.3} ms a step");
    println!(
        "{ranks} ranks, batch {per_rank} each: compute {compute:.3} ms + wait for the slowest {wait:.3} ms + all-reduce {comm:.3} ms = {step:.3} ms a step (rank 0)"
    );
    println!(
        "  rank 0 sent {bytes} bytes a step by its own count; bytes × delay = {:.3} ms of sleep asked, {slept:.3} ms slept",
        delay * bytes as f64 / 1e6
    );
    println!(
        "  all-reduce {:.0}% of the step; speed-up over 1 rank {:.2}; with no wait it would be {:.2}",
        100.0 * comm / step,
        alone / step,
        alone / (compute + comm)
    );
}
