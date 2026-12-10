//! load: a load generator for `serve`.
//!
//! It draws a schedule first: arrivals at random (exponential gaps) at the
//! rate asked for, for the duration asked for, from a seed, so one seed
//! gives the same schedule on every machine. Open loop, the default, sends
//! each request at its scheduled time on a thread of its own, whether or
//! not the earlier ones have been answered, and times it from that
//! scheduled time. `--closed` gives the schedule to a few clients that each
//! wait for an answer before sending again, and time each request from
//! when it was really sent, as a closed-loop tester does.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use capstone_lab::{PORT, Rng, arg, flag};

/// One request: its status code (0 for no answer) and its time in seconds.
type Outcome = (u16, f64);

/// Send one forecast request and return its status code, or 0 if no answer
/// came: the connection refused or reset, or 10 s without a reply.
fn ask(address: SocketAddr, station: u32, hour: u32) -> u16 {
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_secs(2)) else {
        return 0;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let request = format!(
        "GET /forecast?station={station}&hour={hour} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"
    );
    let mut reply = Vec::new();
    if stream.write_all(request.as_bytes()).is_err() || stream.read_to_end(&mut reply).is_err() {
        return 0;
    }
    let status = String::from_utf8_lossy(&reply);
    status
        .split(' ')
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0)
}

/// Sleep until `when`, if it is still to come.
fn wait_until(when: Instant) {
    thread::sleep(when.saturating_duration_since(Instant::now()));
}

/// The `q` quantile of `sorted` by nearest rank: the smallest value that at
/// least a share `q` of the values do not exceed.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let rank = (q * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rate = arg(&args, "--rate", 0.0f64);
    let seconds = arg(&args, "--seconds", 10.0f64);
    let seed = arg(&args, "--seed", 1u64);
    let port = arg(&args, "--port", PORT);
    let clients = arg(&args, "--clients", 4usize).max(1);
    let closed = flag(&args, "--closed");
    if rate <= 0.0 || seconds <= 0.0 {
        eprintln!(
            "usage: load --rate R [--seconds D] [--seed S] [--port P] [--closed [--clients C]]"
        );
        std::process::exit(2);
    }
    let address: SocketAddr = ([127, 0, 0, 1], port).into();

    // The schedule: when each request is due, and what it asks for.
    let mut rng = Rng::new(seed);
    let mut plan = Vec::new();
    let mut at = rng.exponential(1.0 / rate);
    while at < seconds {
        plan.push((at, rng.below(400), rng.below(168)));
        at += rng.exponential(1.0 / rate);
    }

    let start = Instant::now() + Duration::from_millis(100);
    let outcomes: Vec<Outcome> = if closed {
        // Each client takes every `clients`-th request of the schedule, sends
        // it when it is due or, if late, as soon as its last answer is in.
        thread::scope(|scope| {
            let runs: Vec<_> = (0..clients)
                .map(|c| {
                    let plan = &plan;
                    scope.spawn(move || {
                        let mut out = Vec::new();
                        for &(due, station, hour) in plan.iter().skip(c).step_by(clients) {
                            wait_until(start + Duration::from_secs_f64(due));
                            if start.elapsed().as_secs_f64() >= seconds {
                                break;
                            }
                            let sent = Instant::now();
                            let code = ask(address, station, hour);
                            out.push((code, sent.elapsed().as_secs_f64()));
                        }
                        out
                    })
                })
                .collect();
            runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
        })
    } else {
        // A thread for each request, started at its scheduled time; each
        // sends its outcome back and ends, and its memory goes with it.
        let (tx, rx) = mpsc::channel();
        for &(due, station, hour) in &plan {
            let due = start + Duration::from_secs_f64(due);
            wait_until(due);
            let tx = tx.clone();
            let one = thread::Builder::new().stack_size(64 * 1024).spawn(move || {
                let code = ask(address, station, hour);
                let _ = tx.send((code, due.elapsed().as_secs_f64()));
            });
            one.expect("cannot start a thread");
        }
        drop(tx);
        rx.iter().collect()
    };

    let how = if closed {
        format!("closed loop, {clients} clients, each waiting for its answer")
    } else {
        "open loop".to_owned()
    };
    println!(
        "{how}: {rate} a second for {seconds} s from seed {seed}: {} scheduled, {} sent",
        plan.len(),
        outcomes.len()
    );
    let mut codes: Vec<u16> = outcomes.iter().map(|o| o.0).collect();
    codes.sort_unstable();
    codes.dedup();
    let counts: Vec<String> = codes
        .iter()
        .map(|code| {
            let n = outcomes.iter().filter(|o| o.0 == *code).count();
            match code {
                0 => format!("no answer {n}"),
                _ => format!("{code}: {n}"),
            }
        })
        .collect();
    println!("answers by status: {}", counts.join(", "));
    let mut ok: Vec<f64> = outcomes
        .iter()
        .filter(|o| o.0 == 200)
        .map(|o| o.1)
        .collect();
    if ok.is_empty() {
        println!("no request was answered with 200");
        return;
    }
    ok.sort_by(f64::total_cmp);
    let ms = |s: f64| format!("{:.1} ms", s * 1000.0);
    let mean = ok.iter().sum::<f64>() / ok.len() as f64;
    let from = if closed {
        "the real send"
    } else {
        "the scheduled send"
    };
    println!(
        "200s, timed from {from}: p50 {}  p90 {}  p99 {}  max {}  mean {}",
        ms(quantile(&ok, 0.50)),
        ms(quantile(&ok, 0.90)),
        ms(quantile(&ok, 0.99)),
        ms(ok[ok.len() - 1]),
        ms(mean)
    );
    let fast = ok.iter().filter(|s| **s <= 0.2).count();
    println!(
        "answered 200 within 200 ms: {fast} of {} sent, {:.2}%",
        outcomes.len(),
        100.0 * fast as f64 / outcomes.len() as f64
    );
}
