//! `resume [--dir run] [--steps 300] [--every 50] [--stop-after K]
//!         [--forget-rng] [--step-ms 0]`
//!
//! Training that survives being killed. The toy model learns from 4096
//! tickets, 64 a step, with SGD and momentum 0.9, a learning rate halved
//! every epoch (64 steps), each epoch's order shuffled from the seed and the
//! epoch, and dropout on the inputs drawn from a generator. Every `--every`
//! steps it writes a checkpoint, atomically: to `DIR/ckpt.tmp`, fsync,
//! rename over `DIR/ckpt`, fsync the directory. Kill it at any moment
//! (Ctrl-C); started again with the same DIR, it resumes from the last
//! checkpoint and repeats the steps since. `--stop-after K` stops it by
//! itself after step K, at the same place every time; `--forget-rng`
//! resumes with the generator back at its seed instead of the saved one;
//! `--step-ms` makes every step that much longer, to give you time.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::thread;
use std::time::Duration;
use training_lab::*;

const TICKETS: usize = 4096;
const BATCH: usize = 64;
const SEED: u64 = 1;
const KEEP: f32 = 0.9;

/// Everything the next step depends on.
struct State {
    step: u64,
    rng: Rng,
    w: Vec<f32>,
    v: Vec<f32>,
}

const SIZE: usize = 4 + 8 + 8 + 8 * PARAMS;

fn encode(s: &State) -> Vec<u8> {
    let mut out = Vec::with_capacity(SIZE);
    out.extend_from_slice(b"CKPT");
    out.extend_from_slice(&s.step.to_le_bytes());
    out.extend_from_slice(&s.rng.0.to_le_bytes());
    for x in s.w.iter().chain(&s.v) {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

fn decode(b: &[u8]) -> State {
    assert!(
        b.len() == SIZE && &b[..4] == b"CKPT",
        "not a whole checkpoint: {} bytes",
        b.len()
    );
    let u = |at: usize| u64::from_le_bytes(b[at..at + 8].try_into().unwrap());
    let f: Vec<f32> = b[20..]
        .chunks(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    State {
        step: u(4),
        rng: Rng(u(12)),
        w: f[..PARAMS].to_vec(),
        v: f[PARAMS..].to_vec(),
    }
}

/// Write to a temporary name, fsync it, rename it over the old one, fsync
/// the directory: a crash leaves the old checkpoint or the new one.
fn save(dir: &Path, s: &State) {
    let tmp = dir.join("ckpt.tmp");
    let mut f = File::create(&tmp).unwrap();
    f.write_all(&encode(s)).unwrap();
    f.sync_all().unwrap();
    drop(f);
    fs::rename(&tmp, dir.join("ckpt")).unwrap();
    File::open(dir).unwrap().sync_all().unwrap();
}

fn main() {
    let args = Args::read();
    let dir = Path::new(&args.get("dir", "run".to_owned())).to_path_buf();
    let steps: u64 = args.get("steps", 300);
    let every: u64 = args.get("every", 50);
    let stop_after: u64 = args.get("stop-after", u64::MAX);
    let step_ms: u64 = args.get("step-ms", 0);
    fs::create_dir_all(&dir).unwrap();
    println!(
        "{steps} steps of {BATCH} tickets, SGD momentum 0.9, lr 0.2 halved every {} steps, dropout keeps {KEEP}, checkpoint every {every} steps in {}",
        TICKETS / BATCH,
        dir.join("ckpt").display()
    );

    let mut s = match fs::read(dir.join("ckpt")) {
        Ok(bytes) => {
            let mut s = decode(&bytes);
            if args.has("forget-rng") {
                s.rng = Rng(SEED);
                println!("resumed at step {}, the generator back at its seed", s.step);
            } else {
                println!("resumed at step {}", s.step);
            }
            s
        }
        Err(_) => {
            println!("no checkpoint: starting at step 0");
            State {
                step: 0,
                rng: Rng(SEED),
                w: init(SEED),
                v: vec![0.0; PARAMS],
            }
        }
    };

    let t = teacher();
    let mut g = vec![0.0; PARAMS];
    let mut last = f32::NAN;
    while s.step < steps {
        let epoch = s.step as usize / (TICKETS / BATCH);
        let at = s.step as usize % (TICKETS / BATCH) * BATCH;
        let order = Rng(SEED * 1000 + epoch as u64).shuffle(TICKETS); // seed + epoch
        let ids: Vec<u64> = order[at..at + BATCH].iter().map(|&i| i as u64).collect();
        let mut b = batch(&ids, &t);
        for x in b.x.iter_mut() {
            *x = if s.rng.unit() < KEEP { *x / KEEP } else { 0.0 }; // dropout
        }
        last = gradient(&s.w, &b, &mut g);
        let lr = 0.2 * 0.5f32.powi(epoch as i32);
        for ((w, v), d) in s.w.iter_mut().zip(s.v.iter_mut()).zip(&g) {
            *v = 0.9 * *v + d;
            *w -= lr * *v;
        }
        s.step += 1;
        thread::sleep(Duration::from_millis(step_ms));
        if s.step % every == 0 {
            save(&dir, &s);
            println!("step {:>3}: loss {last:.4}, checkpoint written", s.step);
        }
        if s.step == stop_after {
            println!(
                "stopped after step {stop_after}, as --stop-after asked; the checkpoint holds step {}",
                stop_after / every * every
            );
            std::process::exit(3);
        }
    }
    let loss = if last.is_nan() {
        "none run".to_owned()
    } else {
        format!("{last:.4}")
    };
    println!(
        "done at step {}: last loss {loss}; weights {:016x}, momentum {:016x}",
        s.step,
        fingerprint(&s.w),
        fingerprint(&s.v)
    );
}
