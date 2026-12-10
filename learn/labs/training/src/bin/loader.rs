//! `loader WORKERS [--cost-us 100] [--model-us 800] [--batch 32]
//!        [--batches 400] [--prefetch 2] [--spin]`
//!
//! A data loader in miniature. WORKERS threads each build every WORKERS-th
//! batch; a ticket costs `--cost-us` µs; finished batches wait in a queue
//! that holds WORKERS × `--prefetch` of them; the "model" takes a batch
//! every `--model-us` µs. The cost is a sleep, as a wait for storage is,
//! so it is the same on every machine; with `--spin` it is a busy loop
//! instead, which needs a core of its own, as decoding does.
//! WORKERS 0: the model's own thread makes each batch, in turns.

use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::{Duration, Instant};
use training_lab::Args;

/// Spend `d` making a batch: asleep, or busy on a core.
fn work(d: Duration, spin: bool) {
    if spin {
        let t = Instant::now();
        while t.elapsed() < d {
            std::hint::spin_loop();
        }
    } else {
        thread::sleep(d);
    }
}

fn main() {
    let args = Args::read();
    let workers: usize = args
        .words
        .first()
        .map_or(1, |w| w.parse().expect("WORKERS"));
    let cost_us: f64 = args.get("cost-us", 100.0);
    let model_us: f64 = args.get("model-us", 800.0);
    let size: usize = args.get("batch", 32);
    let batches: usize = args.get("batches", 400);
    let prefetch: usize = args.get("prefetch", 2);
    let spin = args.has("spin");
    let make = Duration::from_secs_f64(cost_us * size as f64 / 1e6);
    let model = Duration::from_secs_f64(model_us / 1e6);

    let start = Instant::now();
    let mut waited = Duration::ZERO;
    if workers == 0 {
        for _ in 0..batches {
            let t = Instant::now();
            work(make, spin);
            waited += t.elapsed();
            thread::sleep(model);
        }
    } else {
        let (tx, rx) = sync_channel::<usize>(workers * prefetch);
        for w in 0..workers {
            let tx = tx.clone();
            thread::spawn(move || {
                for b in (w..batches).step_by(workers) {
                    work(make, spin);
                    if tx.send(b).is_err() {
                        return;
                    }
                }
            });
        }
        drop(tx);
        loop {
            let t = Instant::now();
            let Ok(_batch) = rx.recv() else { break };
            waited += t.elapsed(); // the model had nothing to do
            thread::sleep(model);
        }
    }
    let secs = start.elapsed().as_secs_f64();
    let rate = (batches * size) as f64 / secs;
    println!(
        "ceilings: the model {:.0} samples/s, one worker {:.0} samples/s",
        size as f64 / model.as_secs_f64(),
        1e6 / cost_us
    );
    println!(
        "workers {workers}, prefetch {prefetch}, {}: {batches} batches of {size} in {secs:.2} s, {rate:.0} samples/s; the model waited {:.0}% of the time",
        if spin { "spin" } else { "sleep" },
        100.0 * waited.as_secs_f64() / secs
    );
}
