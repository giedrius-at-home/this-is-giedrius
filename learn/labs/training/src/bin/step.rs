//! `step [--batch 256] [--steps 300] [--loader-ms 0] [--queue 0]`
//!
//! The course's toy training loop, each phase timed: load a batch (make
//! and label 256 tickets), forward, loss, backward, the SGD update. The
//! first 20 steps are thrown away. `--loader-ms 3` makes the loader sleep
//! 3 ms a batch, as a slow disk or decoder would; `--queue 4` moves the
//! loader into a thread of its own, joined to the loop by a queue of 4
//! batches, so that it works while the model does.

use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::{Duration, Instant};
use training_lab::*;

const KEPT_FROM: usize = 20;

/// Batch `k`: tickets k·size to (k + 1)·size, made and labelled, then the
/// sleep that stands for a slow loader.
fn load(k: usize, size: usize, loader_ms: f64, t: &[f32]) -> Batch {
    let ids: Vec<u64> = (k * size..(k + 1) * size).map(|i| i as u64).collect();
    let b = batch(&ids, t);
    thread::sleep(Duration::from_secs_f64(loader_ms / 1e3));
    b
}

fn main() {
    let args = Args::read();
    let size: usize = args.get("batch", 256);
    let steps: usize = args.get("steps", 300);
    let loader_ms: f64 = args.get("loader-ms", 0.0);
    let queue: usize = args.get("queue", 0);
    let t = teacher();
    let rx = (queue > 0).then(|| {
        let (tx, rx) = sync_channel(queue);
        let t = t.clone();
        thread::spawn(move || {
            for k in 0..steps {
                if tx.send(load(k, size, loader_ms, &t)).is_err() {
                    return;
                }
            }
        });
        rx
    });

    let mut p = init(1);
    let (mut h, mut z, mut dz, mut g) = (Vec::new(), Vec::new(), Vec::new(), vec![0.0; PARAMS]);
    let (mut sums, mut first, mut losses, mut back_work) = ([0.0f64; 5], 0.0, Vec::new(), 0);
    for k in 0..steps {
        let start = Instant::now();
        let mut at = start;
        let mut lap = || {
            let ms = at.elapsed().as_secs_f64() * 1e3;
            at = Instant::now();
            ms
        };
        let b = match &rx {
            Some(rx) => rx.recv().unwrap(), // waits only when the queue is empty
            None => load(k, size, loader_ms, &t),
        };
        let mut ms = [lap(), 0.0, 0.0, 0.0, 0.0];
        forward(&p, &b, &mut h, &mut z);
        ms[1] = lap();
        losses.push(loss(&z, &b.y, size as f32, &mut dz));
        ms[2] = lap();
        back_work += backward(&p, &b, &h, &dz, &mut g);
        ms[3] = lap();
        sgd(&mut p, &g, 0.5);
        ms[4] = lap();
        if k == 0 {
            first = start.elapsed().as_secs_f64() * 1e3;
        }
        if k >= KEPT_FROM {
            for (s, m) in sums.iter_mut().zip(ms) {
                *s += m;
            }
        }
    }

    let where_ = if queue > 0 {
        format!("in its own thread, queue of {queue}")
    } else {
        "in the training loop".to_owned()
    };
    println!(
        "{FEATURES} features, {HIDDEN} hidden, {CLASSES} classes, batch {size}, {PARAMS} parameters; loader sleeps {loader_ms} ms a batch, {where_}"
    );
    println!(
        "multiply-adds a ticket: load {} (the teacher's label), forward {FORWARD_WORK}, backward {} (mean over the run)",
        FEATURES * CLASSES,
        back_work / (steps * size) as u64
    );
    let kept = (steps - KEPT_FROM) as f64;
    let step: f64 = sums.iter().sum::<f64>() / kept;
    println!(
        "steps {}..{steps} kept, first step {first:.2} ms",
        KEPT_FROM + 1
    );
    for (name, s) in ["load", "forward", "loss", "backward", "optimiser"]
        .iter()
        .zip(sums)
    {
        let ms = s / kept;
        println!("  {name:<10} {ms:>6.3} ms  {:>5.1}%", 100.0 * ms / step);
    }
    println!(
        "  step       {step:>6.3} ms  {:.0} samples/s  loss {:.3} -> {:.3}",
        size as f64 / step * 1e3,
        losses[0],
        losses[steps - 1]
    );
}
