//! The program, given: it trains, counts and times, on your library.
//!
//! ```text
//! grad-average train   [--ranks 1] [--tickets 4096] [--batch 32] [--steps 200]
//!                      [--lr 0.05] [--seed 0] [--algorithm ring|tree|one]
//!                      [--transport memory|tcp] [--accumulate 1] [--half]
//!                      [--scale 1] [--growth 0]
//!                      [--checkpoint DIR] [--every 50] [--stop-after K]
//! grad-average bytes   [--ranks 2,4,8] [--floats 9352]
//! grad-average link    [--ranks 2] [--tickets 8192] [--batch 512] [--steps 40]
//!                      [--delay-per-mb 0,8,80]
//! grad-average tickets [--tickets 4096]
//! ```
//!
//! `train` trains on `--ranks` ranks, threads of this process joined by
//! channels or by TCP on 127.0.0.1, each with a batch of `--batch`; it
//! prints rank 0's loss every 50 steps and every rank's weights as a
//! fingerprint at the end, with what each sent. With `--checkpoint DIR` it
//! saves every `--every` steps and resumes from DIR when started again;
//! `--stop-after K` stops it after step K as if it had been killed.
//! `bytes` all-reduces a vector of `--floats` values (the model's
//! gradient, by default) by every algorithm at every number of ranks and
//! prints what the ranks sent beside the formulas. `link` times one rank
//! on the whole batch against `--ranks` ranks on equal shares over TCP
//! slowed by `--delay-per-mb` ms a million bytes: the second measurement.
//! `tickets` prints the data set's classes, to compare with `tickets.py`.

use std::process::ExitCode;
use std::thread;
use std::time::Instant;

use grad_average::model::{CLASSES, evaluate};
use grad_average::{
    Algorithm, Config, Counters, DataSet, Finished, PARAMS, Rank, Slowed, State, Trainer,
    Transport, Wire, all_reduce, fingerprint, gradient_sum, in_memory, tcp_mesh, train,
    train_resumable,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("train") => run_train(&args[1..]),
        Some("bytes") => bytes(&args[1..]),
        Some("link") => link(&args[1..]),
        Some("tickets") => tickets(&args[1..]),
        _ => {
            Err("usage: grad-average train|bytes|link|tickets [flags]; see src/main.rs".to_owned())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// The value after `--name`, parsed, or `default`.
fn flag<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, String> {
    match args.iter().position(|a| a == name) {
        None => Ok(default),
        Some(i) => args
            .get(i + 1)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("{name} needs a value of the right kind")),
    }
}

/// A list of numbers after `--name`, as `2,4,8`.
fn list<T: std::str::FromStr>(
    args: &[String],
    name: &str,
    default: &str,
) -> Result<Vec<T>, String> {
    let text = match args.iter().position(|a| a == name) {
        None => default,
        Some(i) => args.get(i + 1).map(String::as_str).unwrap_or(""),
    };
    text.split(',')
        .map(|v| {
            v.trim()
                .parse()
                .map_err(|_| format!("{name}: {v:?} is not a number"))
        })
        .collect()
}

fn switch(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn algorithm(name: &str) -> Result<Algorithm, String> {
    match name {
        "ring" => Ok(Algorithm::Ring),
        "tree" => Ok(Algorithm::Tree),
        "one" => Ok(Algorithm::OneRank),
        _ => Err(format!("--algorithm {name}: ring, tree or one")),
    }
}

fn run_train(args: &[String]) -> Result<(), String> {
    let ranks: usize = flag(args, "--ranks", 1)?;
    let tickets: usize = flag(args, "--tickets", 4096)?;
    let steps: u64 = flag(args, "--steps", 200)?;
    let transport: String = flag(args, "--transport", "memory".to_owned())?;
    let config = Config {
        batch: flag(args, "--batch", 32)?,
        lr: flag(args, "--lr", 0.05)?,
        seed: flag(args, "--seed", 0)?,
        algorithm: algorithm(&flag(args, "--algorithm", "ring".to_owned())?)?,
        accumulate: flag(args, "--accumulate", 1)?,
        half: switch(args, "--half"),
        scale: flag(args, "--scale", 1.0)?,
        growth_interval: flag(args, "--growth", 0)?,
        ..Config::DEFAULT
    };
    let checkpoint: Option<String> = match args.iter().position(|a| a == "--checkpoint") {
        None => None,
        Some(i) => Some(
            args.get(i + 1)
                .ok_or("--checkpoint needs a folder")?
                .clone(),
        ),
    };
    let every: u64 = flag(args, "--every", 50)?;
    let stop_after: Option<u64> = match args.iter().position(|a| a == "--stop-after") {
        None => None,
        Some(_) => Some(flag(args, "--stop-after", 0)?),
    };
    if ranks == 0 || config.batch == 0 || config.accumulate == 0 || tickets == 0 {
        return Err("--ranks, --batch, --accumulate and --tickets must be at least 1".to_owned());
    }
    let data = DataSet::new(tickets);
    println!(
        "{tickets} tickets, {ranks} rank{} of batch {}{}, {} over {transport}{}, lr {} momentum {}",
        if ranks == 1 { "" } else { "s" },
        config.batch,
        if config.accumulate > 1 {
            format!(" x {} micro-batches", config.accumulate)
        } else {
            String::new()
        },
        match config.algorithm {
            Algorithm::Ring => "ring",
            Algorithm::Tree => "tree",
            Algorithm::OneRank => "one rank",
        },
        if config.half {
            format!(", half precision, scale {}", config.scale)
        } else {
            String::new()
        },
        config.lr,
        config.momentum
    );
    let transports: Vec<Box<dyn Transport>> = match transport.as_str() {
        "memory" => in_memory(ranks)
            .into_iter()
            .map(|t| Box::new(t) as Box<dyn Transport>)
            .collect(),
        "tcp" => tcp_mesh(ranks)
            .map_err(|e| format!("tcp: {e}"))?
            .into_iter()
            .map(|t| Box::new(t) as Box<dyn Transport>)
            .collect(),
        other => return Err(format!("--transport {other}: memory or tcp")),
    };
    let (first, ends): (u64, Vec<Finished>) = match &checkpoint {
        None => (
            0,
            train(transports, &data, config, &State::new(&config), steps)
                .map_err(|e| format!("training: {e}"))?,
        ),
        Some(dir) => {
            let dir = std::path::Path::new(dir);
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let first = grad_average::load(dir)
                .map_err(|e| format!("{}: {e}", dir.display()))?
                .map_or(0, |s| s.step);
            if first > 0 {
                println!("resumed at step {first} from {}", dir.display());
            }
            let ends = train_resumable(transports, &data, config, dir, every, steps, stop_after)
                .map_err(|e| format!("training: {e}"))?;
            (first, ends)
        }
    };
    let losses = &ends[0].losses;
    for (i, loss) in losses.iter().enumerate() {
        let step = first + i as u64 + 1;
        if step % 50 == 0 || i + 1 == losses.len() {
            println!("step {step}: rank 0's loss {loss:.4}");
        }
    }
    let (loss, right) = evaluate(&ends[0].state.params, &data);
    println!(
        "after step {}: loss on all {tickets} tickets {loss:.4}, {:.1}% right",
        ends[0].state.step,
        100.0 * right
    );
    for (r, end) in ends.iter().enumerate() {
        let c = end.counters;
        println!(
            "rank {r}: weights {:016x}, sent {} messages, {} bytes",
            fingerprint(&end.state.params),
            c.sent_messages,
            c.sent_bytes
        );
    }
    Ok(())
}

/// Every rank of `p` all-reduces `n` values by `algorithm`: their
/// counters, and whether every rank ended with the same, right sums.
fn reduce_once(p: usize, n: usize, algorithm: Algorithm) -> Result<(Vec<Counters>, bool), String> {
    let out: Vec<Result<(Vec<f32>, Counters), String>> = thread::scope(|s| {
        let handles: Vec<_> = in_memory(p)
            .into_iter()
            .map(|mut t| {
                s.spawn(move || {
                    let r = t.rank();
                    let mut v: Vec<f32> = (0..n).map(|i| ((i + r) % 7) as f32).collect();
                    all_reduce(&mut t, &mut v, algorithm, Wire::F32).map_err(|e| e.to_string())?;
                    Ok((v, t.counters()))
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a rank panicked"))
            .collect()
    });
    let out = out.into_iter().collect::<Result<Vec<_>, String>>()?;
    let want: Vec<f32> = (0..n)
        .map(|i| (0..p).map(|r| ((i + r) % 7) as f32).sum())
        .collect();
    let right = out.iter().all(|(v, _)| *v == want);
    Ok((out.into_iter().map(|(_, c)| c).collect(), right))
}

fn bytes(args: &[String]) -> Result<(), String> {
    let ranks: Vec<usize> = list(args, "--ranks", "2,4,8")?;
    let n: usize = flag(args, "--floats", PARAMS)?;
    let size = 4 * n as u64;
    println!(
        "all-reduce of {n} f32 values, n = {size} bytes; what each rank sent, counted by its transport"
    );
    println!(
        "ranks  algorithm  busiest rank sent  formula     all ranks sent  formula     messages of the busiest  right"
    );
    for &p in &ranks {
        if p == 0 {
            return Err("--ranks: at least 1".to_owned());
        }
        let p64 = p as u64;
        let rounds = u64::from(p.next_power_of_two().trailing_zeros());
        for (name, algorithm, formula) in [
            ("one rank", Algorithm::OneRank, (p64 - 1) * size),
            ("tree", Algorithm::Tree, rounds * size),
            ("ring", Algorithm::Ring, 2 * (p64 - 1) * size / p64),
        ] {
            let (counters, right) = reduce_once(p, n, algorithm)?;
            let busiest = counters
                .iter()
                .max_by_key(|c| c.sent_bytes)
                .copied()
                .unwrap_or_default();
            let all: u64 = counters.iter().map(|c| c.sent_bytes).sum();
            println!(
                "{p:>5}  {name:<9}  {:>17}  {formula:>10}  {all:>14}  {:>10}  {:>23}  {right}",
                busiest.sent_bytes,
                2 * (p64 - 1) * size,
                busiest.sent_messages
            );
        }
    }
    println!(
        "formulas: one rank (P - 1)n, tree ceil(log2 P)n, ring 2(P - 1)n/P; all ranks 2(P - 1)n"
    );
    Ok(())
}

/// Mean ms of `times` after the first `skip`.
fn mean_ms(times: &[f64], skip: usize) -> f64 {
    let kept = &times[skip.min(times.len().saturating_sub(1))..];
    kept.iter().sum::<f64>() / kept.len() as f64
}

fn link(args: &[String]) -> Result<(), String> {
    let ranks: usize = flag(args, "--ranks", 2)?;
    let tickets: usize = flag(args, "--tickets", 8192)?;
    let global: usize = flag(args, "--batch", 512)?;
    let steps: usize = flag(args, "--steps", 40)?;
    let delays: Vec<f64> = list(args, "--delay-per-mb", "0,8,80")?;
    if ranks < 2 || global % ranks != 0 || steps < 2 {
        return Err("--ranks at least 2 dividing --batch, and --steps at least 2".to_owned());
    }
    let skip = (steps / 4).min(5);
    let data = DataSet::new(tickets);
    let alone_config = Config {
        batch: global,
        ..Config::DEFAULT
    };
    let mut alone = Trainer::new(alone_config);
    let mut times = Vec::new();
    for _ in 0..steps {
        let t = Instant::now();
        alone.step(&data);
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let alone_ms = mean_ms(&times, skip);
    let share = global / ranks;
    let params = State::new(&alone_config).params;
    let batch: Vec<usize> = (0..share).collect();
    let mut times = Vec::new();
    for _ in 0..steps {
        let t = Instant::now();
        gradient_sum(&params, &data, &batch);
        times.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let compute_ms = mean_ms(&times, skip);
    let sent = 2 * (ranks - 1) * PARAMS * 4 / ranks;
    println!(
        "{PARAMS} parameters, {} bytes of f32 gradient; a global batch of {global}; {ranks} ranks over TCP with the ring, {sent} bytes a rank a step",
        PARAMS * 4
    );
    println!(
        "1 rank, batch {global}: {alone_ms:.2} ms a step; a batch of {share} computed alone: {compute_ms:.2} ms"
    );
    let config = Config {
        batch: share,
        algorithm: Algorithm::Ring,
        ..Config::DEFAULT
    };
    for delay in delays {
        let mesh = tcp_mesh(ranks).map_err(|e| format!("tcp: {e}"))?;
        let rank0: Result<Vec<f64>, String> = thread::scope(|s| {
            let handles: Vec<_> = mesh
                .into_iter()
                .map(|t| {
                    let data = &data;
                    s.spawn(move || {
                        let slowed = Slowed {
                            inner: t,
                            delay_per_mb: delay,
                        };
                        let mut rank = Rank::new(slowed, data.len(), config, State::new(&config));
                        let mut times = Vec::new();
                        for _ in 0..steps {
                            let t = Instant::now();
                            rank.step(data).map_err(|e| e.to_string())?;
                            times.push(t.elapsed().as_secs_f64() * 1e3);
                        }
                        Ok(times)
                    })
                })
                .collect();
            let mut all: Vec<Result<Vec<f64>, String>> = handles
                .into_iter()
                .map(|h| h.join().expect("a rank panicked"))
                .collect();
            all.swap_remove(0)
        });
        let step_ms = mean_ms(&rank0?, skip);
        println!(
            "delay {delay} ms a million bytes: {ranks} ranks {step_ms:.2} ms a step, of which all but the compute {:.0}%; the delay alone {:.3} ms; speed-up over 1 rank {:.2}",
            100.0 * (1.0 - compute_ms / step_ms).max(0.0),
            delay * sent as f64 / 1e6,
            alone_ms / step_ms
        );
    }
    Ok(())
}

fn tickets(args: &[String]) -> Result<(), String> {
    let n: usize = flag(args, "--tickets", 4096)?;
    let data = DataSet::new(n);
    let counts = data.class_counts();
    let first: Vec<usize> = (0..n.min(16)).map(|i| data.label(i)).collect();
    println!("{n} tickets in {CLASSES} classes: {counts:?}; the first classes {first:?}");
    Ok(())
}
