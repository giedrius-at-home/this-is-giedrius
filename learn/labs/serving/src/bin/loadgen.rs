//! `loadgen open ADDR RATE SECONDS [--slo MS] [--csv FILE] [--seed N]`:
//! an open loop. It draws a schedule of Poisson arrivals at RATE a second
//! for SECONDS, sends each request at its time on a thread of its own,
//! whatever the answers do, and times it from the moment it SHOULD have
//! been sent.
//!
//! `loadgen closed ADDR USERS SECONDS [--slo MS]`: a closed loop. USERS
//! users each send a request, wait for the answer, and send the next at
//! once; each request is timed from its send, as most simple tools do.
//!
//! Both print the statuses, the percentiles of the 200s, a line for each
//! second of the run, the throughput and the goodput: the 200s a second
//! that came within the objective `--slo` (200 ms unless given).

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use serving_lab::{SMALL_STACK, flag, percentile, post};

/// One request's outcome: when it was due (s from the start), its status
/// (0 if it failed), and its latency in ms.
struct Outcome {
    due: f64,
    status: u16,
    ms: f64,
}

/// Exponential gaps with mean 1 ÷ rate from a seeded xorshift: Poisson
/// arrivals, the same schedule for the same seed.
fn schedule(rate: f64, seconds: f64, mut seed: u64) -> Vec<f64> {
    let (mut t, mut times) = (0.0, Vec::new());
    loop {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let u = (seed >> 11) as f64 / (1u64 << 53) as f64; // in [0, 1)
        t += -(1.0 - u).ln() / rate;
        if t >= seconds {
            return times;
        }
        times.push(t);
    }
}

fn open(addr: &str, rate: f64, seconds: f64, seed: u64) -> (Vec<Outcome>, f64) {
    let (tx, rx) = channel();
    let start = Instant::now();
    let mut behind: f64 = 0.0;
    for due in schedule(rate, seconds, seed.max(1)) {
        let at = start + Duration::from_secs_f64(due);
        if let Some(wait) = at.checked_duration_since(Instant::now()) {
            thread::sleep(wait);
        }
        behind = behind.max(at.elapsed().as_secs_f64() * 1e3);
        let (tx, addr) = (tx.clone(), addr.to_string());
        thread::Builder::new()
            .stack_size(SMALL_STACK)
            .spawn(move || {
                let status = post(&addr, "/generate", "Hallo").unwrap_or(0);
                let ms = at.elapsed().as_secs_f64() * 1e3; // from the intended send
                let _ = tx.send(Outcome { due, status, ms });
            })
            .expect("start a thread for a request");
    }
    drop(tx);
    (rx.iter().collect(), behind)
}

fn closed(addr: &str, users: usize, seconds: f64) -> Vec<Outcome> {
    let start = Instant::now();
    let end = start + Duration::from_secs_f64(seconds);
    thread::scope(|s| {
        let handles: Vec<_> = (0..users)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    while Instant::now() < end {
                        let sent = Instant::now();
                        let status = post(addr, "/generate", "Hallo").unwrap_or(0);
                        let ms = sent.elapsed().as_secs_f64() * 1e3; // from the send
                        let due = sent.duration_since(start).as_secs_f64();
                        mine.push(Outcome { due, status, ms });
                    }
                    mine
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap())
            .collect()
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let n = |i: usize| {
        args.get(i)
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| *v > 0.0)
    };
    let (Some(mode), Some(addr), Some(x), Some(seconds)) =
        (args.get(1).map(String::as_str), args.get(2), n(3), n(4))
    else {
        return usage();
    };
    let (Ok(slo), Ok(seed)) = (flag(&args, "--slo", 200.0), flag(&args, "--seed", 1u64)) else {
        return usage();
    };
    let (outcomes, head) = match mode {
        "open" if x <= 1000.0 && seconds <= 60.0 => {
            let (out, behind) = open(addr, x, seconds, seed);
            let head = format!(
                "open loop, {x} a second (Poisson, seed {seed}) for {seconds} s: {} sent, at most {behind:.1} ms behind schedule; latency from the intended send",
                out.len()
            );
            (out, head)
        }
        "closed" if x <= 64.0 && seconds <= 60.0 => {
            let out = closed(addr, x as usize, seconds);
            let head = format!(
                "closed loop, {x} users for {seconds} s: {} sent; latency from the send",
                out.len()
            );
            (out, head)
        }
        _ => return usage(),
    };
    println!("{head}");
    let count = |s: u16| outcomes.iter().filter(|o| o.status == s).count();
    let failed = outcomes
        .iter()
        .filter(|o| ![200, 429, 503].contains(&o.status))
        .count();
    println!(
        "  {} ok (200), {} refused (429), {} expired (503), {failed} failed",
        count(200),
        count(429),
        count(503)
    );
    let ok_ms = |pick: &dyn Fn(&Outcome) -> bool| {
        let mut v: Vec<f64> = outcomes
            .iter()
            .filter(|o| o.status == 200 && pick(o))
            .map(|o| o.ms)
            .collect();
        v.sort_by(f64::total_cmp);
        v
    };
    let all = ok_ms(&|_| true);
    let p = |q| percentile(&all, q);
    if !all.is_empty() {
        println!(
            "  200s, ms: p50 {:.1}  p90 {:.1}  p99 {:.1}  max {:.1}",
            p(50.0),
            p(90.0),
            p(99.0),
            p(100.0)
        );
    }
    for second in 0..seconds.ceil() as usize {
        let inside = |o: &Outcome| o.due as usize == second;
        let v = ok_ms(&inside);
        let sent = outcomes.iter().filter(|o| inside(o)).count();
        let ok = if v.is_empty() {
            "no 200s".to_string()
        } else {
            format!(
                "p50 {:7.1} ms, max {:7.1} ms",
                percentile(&v, 50.0),
                percentile(&v, 100.0)
            )
        };
        println!("  second {second}: {sent:3} sent, {:3} ok, {ok}", v.len());
    }
    let good = all.iter().filter(|&&ms| ms <= slo).count();
    // Both are counted over the run, from its start to its last answer.
    let span = outcomes
        .iter()
        .map(|o| o.due + o.ms / 1e3)
        .fold(seconds, f64::max);
    let (thr, goodput) = (all.len() as f64 / span, good as f64 / span);
    println!(
        "  over {span:.1} s to the last answer: throughput {thr:.1} ok a second; goodput {goodput:.1} a second within {slo} ms"
    );
    let csv: Result<String, _> = flag(&args, "--csv", String::new());
    if let Ok(file) = csv.as_ref().map(String::as_str)
        && !file.is_empty()
    {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)
            .expect("open the CSV");
        if f.metadata().map(|m| m.len() == 0).unwrap_or(false) {
            writeln!(
                f,
                "mode,load,sent,ok,refused,expired,p50_ms,p99_ms,throughput,goodput"
            )
            .unwrap();
        }
        writeln!(
            f,
            "{mode},{x},{},{},{},{},{:.1},{:.1},{thr:.1},{goodput:.1}",
            outcomes.len(),
            all.len(),
            count(429),
            count(503),
            p(50.0),
            p(99.0)
        )
        .unwrap();
    }
}

fn usage() {
    eprintln!(
        "usage: loadgen open ADDR RATE SECONDS [--slo MS] [--csv FILE] [--seed N]\n       loadgen closed ADDR USERS SECONDS [--slo MS]\n(RATE up to 1000 a second, USERS up to 64, SECONDS up to 60)"
    );
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::schedule;

    #[test]
    fn the_schedule_has_the_rate_and_is_repeatable() {
        let a = schedule(50.0, 100.0, 1);
        assert_eq!(a, schedule(50.0, 100.0, 1));
        let per_second = a.len() as f64 / 100.0;
        assert!((per_second - 50.0).abs() < 2.0, "{per_second}");
        assert!(a.windows(2).all(|w| w[0] < w[1]) && *a.last().unwrap() < 100.0);
    }
}
