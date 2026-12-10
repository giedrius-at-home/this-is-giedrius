//! The program, given: it serves, loads and simulates, on your library.
//!
//! ```text
//! batch-server serve    [--port 0] [--slots 8] [--mode continuous|static]
//!                       [--blocks 512] [--block-size 16] [--queue 256]
//!                       [--max-tokens 16] [--deadline-ms 0]
//!                       [--stall-every-ms 0] [--stall-ms 0]
//!                       [--step-ms 0] [--seq-ms 0] [--for 60]
//! batch-server open     ADDR [--rate 20] [--seconds 5] [--poisson] [--seed 1]
//!                       [--prompt TEXT] [--max-tokens 16]
//! batch-server closed   ADDR [--users 1] [--requests 100] [--interval-ms 0]
//!                       [--prompt TEXT] [--max-tokens 16]
//! batch-server curve    [--slots 1,8] [--rates 20,40,80,160] [--seconds 2]
//!                       [--step-ms 2] [--seq-ms 0.25]
//! batch-server omission [--rate 20] [--seconds 6] [--stall-ms 1000]
//!                       [--step-ms 2] [--seq-ms 0.25]
//! batch-server sim      [--requests 200] [--min 50] [--max 500] [--prompt 16]
//!                       [--slots 8] [--block-size 16] [--seed 3]
//! ```
//!
//! `serve` listens on 127.0.0.1 only, prints its address, and stops by
//! itself after `--for` seconds. `open` and `closed` load a server and
//! print a report. `curve` and `omission` start their own servers, one
//! after another, and load them: the first two measurements. `sim` runs
//! the scheduler on a mix of answers, statically and continuously, with
//! no server and no clock: the last two.

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use batch_server::model::{MAX_CONTEXT, Macs, Model, SplitMix64};
use batch_server::{
    BlockPool, Clock, Cost, MS, Mode, Queue, QueueConfig, RealClock, Request, SECOND, SchedConfig,
    Scheduler, Server, ServerConfig, Stall, Target, constant_schedule, format_report,
    poisson_schedule, report, run_closed, run_open,
};

/// The prompt every load sends unless told otherwise: a resident's
/// question to the help desk, in the model's alphabet.
const PROMPT: &str = "wanneer wordt het grofvuil opgehaald?";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("serve") => serve(&args[1..]),
        Some("open") => open(&args[1..]),
        Some("closed") => closed(&args[1..]),
        Some("curve") => curve(&args[1..]),
        Some("omission") => omission(&args[1..]),
        Some("sim") => sim(&args[1..]),
        _ => Err(
            "usage: batch-server serve|open|closed|curve|omission|sim [flags]; see src/main.rs"
                .to_owned(),
        ),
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

/// A list of numbers after `--name`, as `1,8`.
fn list<T: std::str::FromStr>(
    args: &[String],
    name: &str,
    default: &str,
) -> Result<Vec<T>, String> {
    let text: String = flag(args, name, default.to_owned())?;
    text.split(',')
        .map(|v| {
            v.trim()
                .parse()
                .map_err(|_| format!("{name}: {v:?} is not a number"))
        })
        .collect()
}

/// Milliseconds as given on the command line (fractions allowed), in µs.
fn ms(args: &[String], name: &str, default: f64) -> Result<u64, String> {
    let v: f64 = flag(args, name, default)?;
    Ok((v * MS as f64).round() as u64)
}

fn config(args: &[String]) -> Result<ServerConfig, String> {
    let mut config = ServerConfig::default();
    config.sched.max_seqs = flag(args, "--slots", config.sched.max_seqs)?;
    config.sched.mode = match flag(args, "--mode", "continuous".to_owned())?.as_str() {
        "continuous" => Mode::Continuous,
        "static" => Mode::Static,
        other => return Err(format!("--mode is continuous or static, not {other}")),
    };
    config.blocks = flag(args, "--blocks", config.blocks)?;
    config.block_size = flag(args, "--block-size", config.block_size)?;
    config.queue.max_requests = flag(args, "--queue", config.queue.max_requests)?;
    config.max_tokens = flag(args, "--max-tokens", config.max_tokens)?;
    let deadline = ms(args, "--deadline-ms", 0.0)?;
    config.deadline = (deadline > 0).then_some(deadline);
    let (every, length) = (
        ms(args, "--stall-every-ms", 0.0)?,
        ms(args, "--stall-ms", 0.0)?,
    );
    config.stall = (every > 0 && length > 0).then_some(Stall { every, length });
    let (t0, t1) = (ms(args, "--step-ms", 0.0)?, ms(args, "--seq-ms", 0.0)?);
    config.pace = (t0 > 0 || t1 > 0).then_some(Cost { t0, t1 });
    if config.sched.max_seqs == 0 || config.blocks == 0 || config.block_size == 0 {
        return Err("--slots, --blocks and --block-size must be above 0".to_owned());
    }
    Ok(config)
}

fn serve(args: &[String]) -> Result<(), String> {
    let config = config(args)?;
    let port: u16 = flag(args, "--port", 0)?;
    let seconds: u64 = flag(args, "--for", 60)?;
    let server = Server::start(config, Model::new(), Arc::new(RealClock::new()), port)
        .map_err(|e| format!("cannot listen: {e}"))?;
    println!("listening on {}", server.addr());
    std::thread::sleep(Duration::from_secs(seconds));
    server.stop();
    Ok(())
}

fn target(args: &[String], addr: Option<&String>) -> Result<Target, String> {
    let addr = addr
        .ok_or("the server's address, as 127.0.0.1:PORT, comes first")?
        .parse()
        .map_err(|e| format!("not an address: {e}"))?;
    Ok(Target {
        addr,
        prompt: flag(args, "--prompt", PROMPT.to_owned())?,
        max_tokens: flag(args, "--max-tokens", 16)?,
        timeout: Duration::from_secs(10),
    })
}

fn open(args: &[String]) -> Result<(), String> {
    let target = target(args, args.first())?;
    let rate: f64 = flag(args, "--rate", 20.0)?;
    let seconds: f64 = flag(args, "--seconds", 5.0)?;
    if !(rate > 0.0 && seconds > 0.0 && seconds <= 60.0) {
        return Err("--rate above 0, --seconds above 0 and at most 60".to_owned());
    }
    let schedule = if args.iter().any(|a| a == "--poisson") {
        poisson_schedule(rate, seconds, flag(args, "--seed", 1)?)
    } else {
        constant_schedule(rate, seconds)
    };
    let outcomes = run_open(&target, &schedule, &RealClock::new());
    print!("{}", format_report(&report(&outcomes, None)));
    Ok(())
}

fn closed(args: &[String]) -> Result<(), String> {
    let target = target(args, args.first())?;
    let users: usize = flag(args, "--users", 1)?;
    let requests: usize = flag(args, "--requests", 100)?;
    let interval = ms(args, "--interval-ms", 0.0)?;
    let outcomes = run_closed(&target, users, requests, &RealClock::new());
    println!("as measured:");
    print!("{}", format_report(&report(&outcomes, None)));
    if interval > 0 {
        println!(
            "corrected for an interval of {} ms:",
            interval as f64 / MS as f64
        );
        print!("{}", format_report(&report(&outcomes, Some(interval))));
    }
    Ok(())
}

/// `args` without the flags in `names` and their values.
fn without(args: &[String], names: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    let mut skip = false;
    for arg in args {
        if skip {
            skip = false;
        } else if names.contains(&arg.as_str()) {
            skip = true;
        } else {
            out.push(arg.clone());
        }
    }
    out
}

/// A server of its own on a free port, with `slots`, paced as the flags
/// say; the closure loads it; then it stops.
fn with_server<R>(
    args: &[String],
    slots: usize,
    stall: Option<Stall>,
    load: impl FnOnce(Target) -> R,
) -> Result<R, String> {
    // The caller has read the slots and the stall in its own way (`curve`
    // takes a list of slots): `config` must not read them again.
    let mut config = config(&without(
        args,
        &["--slots", "--stall-every-ms", "--stall-ms"],
    ))?;
    config.sched.max_seqs = slots;
    config.stall = stall;
    if config.pace.is_none() {
        config.pace = Some(Cost {
            t0: ms(args, "--step-ms", 2.0)?,
            t1: ms(args, "--seq-ms", 0.25)?,
        });
    }
    let server = Server::start(config, Model::new(), Arc::new(RealClock::new()), 0)
        .map_err(|e| format!("cannot listen: {e}"))?;
    let target = Target {
        addr: server.addr(),
        prompt: PROMPT.to_owned(),
        max_tokens: flag(args, "--max-tokens", 16)?,
        timeout: Duration::from_secs(10),
    };
    let out = load(target);
    server.stop();
    Ok(out)
}

fn curve(args: &[String]) -> Result<(), String> {
    let slots: Vec<usize> = list(args, "--slots", "1,8")?;
    let rates: Vec<f64> = list(args, "--rates", "20,40,80,160")?;
    let seconds: f64 = flag(args, "--seconds", 2.0)?;
    if seconds * slots.len() as f64 * rates.len() as f64 > 60.0 {
        return Err("keep the whole curve under a minute: fewer rates or seconds".to_owned());
    }
    println!("slots,rate,sent,ok,refused,failed,ok_per_s,p50_ms,p99_ms");
    for s in slots {
        for rate in &rates {
            let schedule = constant_schedule(*rate, seconds);
            let outcomes = with_server(args, s, None, |t| {
                run_open(&t, &schedule, &RealClock::new())
            })?;
            let r = report(&outcomes, None);
            // Throughput: the answers over the time from the first send
            // to the last answer, which is longer than the schedule when
            // the server falls behind.
            let first = outcomes.iter().map(|o| o.intended).min().unwrap_or(0);
            let last = outcomes.iter().map(|o| o.done).max().unwrap_or(0);
            let span = (last.saturating_sub(first)).max(1) as f64 / SECOND as f64;
            let p = |q: f64| {
                r.latency
                    .percentile(q)
                    .map_or(f64::NAN, |v| v as f64 / MS as f64)
            };
            println!(
                "{s},{rate},{},{},{},{},{:.1},{:.1},{:.1}",
                r.sent,
                r.ok,
                r.refused,
                r.failed,
                r.ok as f64 / span,
                p(50.0),
                p(99.0)
            );
        }
    }
    Ok(())
}

fn omission(args: &[String]) -> Result<(), String> {
    let rate: f64 = flag(args, "--rate", 20.0)?;
    let seconds: f64 = flag(args, "--seconds", 6.0)?;
    let stall_ms = ms(args, "--stall-ms", 1000.0)?;
    if !(rate > 0.0 && seconds > 0.0 && seconds <= 20.0) {
        return Err("--rate above 0, --seconds above 0 and at most 20".to_owned());
    }
    // One stall, two thirds of the way in; the next would come after the
    // run.
    let stall = Some(Stall {
        every: (seconds * SECOND as f64 * 2.0 / 3.0) as u64,
        length: stall_ms,
    });
    let interval = (SECOND as f64 / rate) as u64;
    let schedule = constant_schedule(rate, seconds);
    let open = with_server(args, 8, stall, |t| {
        run_open(&t, &schedule, &RealClock::new())
    })?;
    // One user that sends as soon as each answer is in, for as many
    // requests as the open loop sent.
    let closed = with_server(args, 8, stall, |t| {
        let clock = RealClock::new();
        let mut out = Vec::new();
        for i in 0..schedule.len() {
            // Never ahead of the schedule: a user that waits for its turn.
            clock.sleep_until(i as u64 * interval);
            out.extend(run_closed(&t, 1, 1, &clock));
        }
        out
    })?;
    println!(
        "a stall of {} ms in {} s at {rate} a second:",
        stall_ms / MS,
        seconds
    );
    println!("open loop, timed from the schedule:");
    print!("{}", format_report(&report(&open, None)));
    println!("closed loop, timed from the send:");
    print!("{}", format_report(&report(&closed, None)));
    println!(
        "closed loop, corrected for an interval of {} ms:",
        interval as f64 / MS as f64
    );
    print!("{}", format_report(&report(&closed, Some(interval))));
    Ok(())
}

/// What one way of batching did with the mix.
struct Run {
    steps: u64,
    idle: u64,
    peak_blocks: usize,
    mean_finish: f64,
}

fn run_mix(mix: &[(Vec<u32>, usize)], mode: Mode, slots: usize, block_size: usize) -> Run {
    let model = Model::new();
    let blocks = slots * MAX_CONTEXT.div_ceil(block_size);
    let mut scheduler = Scheduler::new(
        SchedConfig {
            mode,
            max_seqs: slots,
        },
        BlockPool::new(blocks, block_size),
        Queue::new(QueueConfig::UNBOUNDED),
    );
    for (id, (prompt, max_new)) in mix.iter().enumerate() {
        let request = Request {
            id: id as u64,
            prompt: prompt.clone(),
            max_new: *max_new,
            arrival: 0,
            deadline: None,
        };
        scheduler.submit(request, 0).expect("the mix fits");
    }
    let mut macs = Macs::default();
    let (mut idle, mut peak, mut finish_sum) = (0, 0, 0);
    while !scheduler.is_idle() {
        let step = scheduler.step(&model, 0, &mut macs);
        idle += (slots - step.computed()) as u64;
        peak = peak.max(step.blocks_used);
        finish_sum += step.finished.len() as u64 * step.number;
    }
    Run {
        steps: scheduler.steps(),
        idle,
        peak_blocks: peak,
        mean_finish: finish_sum as f64 / mix.len() as f64,
    }
}

fn sim(args: &[String]) -> Result<(), String> {
    let n: usize = flag(args, "--requests", 200)?;
    let (low, high): (u64, u64) = (flag(args, "--min", 50)?, flag(args, "--max", 500)?);
    let prompt: usize = flag(args, "--prompt", 16)?;
    let slots: usize = flag(args, "--slots", 8)?;
    let block_size: usize = flag(args, "--block-size", 16)?;
    let seed: u64 = flag(args, "--seed", 3)?;
    if low == 0 || low > high || prompt == 0 || prompt + high as usize > MAX_CONTEXT {
        return Err(format!(
            "answers of 1 to {} tokens with the prompt",
            MAX_CONTEXT
        ));
    }
    if slots == 0 || block_size == 0 || n == 0 {
        return Err("--requests, --slots and --block-size must be above 0".to_owned());
    }
    let mut rng = SplitMix64::new(seed);
    let mix: Vec<(Vec<u32>, usize)> = (0..n)
        .map(|_| {
            let p = (0..prompt).map(|_| rng.range(0, 31) as u32).collect();
            (p, rng.range(low, high) as usize)
        })
        .collect();
    let tokens: usize = mix.iter().map(|(_, m)| m).sum();
    println!(
        "{n} answers of {low} to {high} tokens (uniform, seed {seed}), {tokens} tokens; prompts of {prompt}; {slots} slots; blocks of {block_size}"
    );
    let contiguous = slots * MAX_CONTEXT.div_ceil(block_size);
    println!(
        "batching      steps  idle slot-steps  idle share  mean finish  peak blocks  of contiguous"
    );
    let mut runs = Vec::new();
    for (name, mode) in [("static", Mode::Static), ("continuous", Mode::Continuous)] {
        let r = run_mix(&mix, mode, slots, block_size);
        println!(
            "{name:<10} {:>8} {:>16} {:>10.1}% {:>12.0} {:>12} {:>13.1}%",
            r.steps,
            r.idle,
            100.0 * r.idle as f64 / (r.steps as f64 * slots as f64),
            r.mean_finish,
            r.peak_blocks,
            100.0 * r.peak_blocks as f64 / contiguous as f64
        );
        runs.push(r);
    }
    let (s, c) = (&runs[0], &runs[1]);
    println!(
        "continuous saves {} of {} slot-steps ({:.1}%); contiguous reservation of {MAX_CONTEXT} tokens a slot holds {contiguous} blocks",
        s.steps * slots as u64 - c.steps * slots as u64,
        s.steps * slots as u64,
        100.0 * (s.steps - c.steps) as f64 / s.steps as f64
    );
    Ok(())
}
