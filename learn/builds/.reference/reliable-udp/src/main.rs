//! GIVEN: the program. You do not write this file.
//!
//! It stands on your library: `send` and `recv` move a file over a real
//! UDP socket with `net::send_file` and `net::recv_file`; `loopback` runs
//! both ends in one process over 127.0.0.1; `sim-goodput` and
//! `sim-recover` take the measurements in the simulator. Run it with
//! `cargo run --release -- <command> ...`; every command prints what it
//! measured and the settings it used.
//!
//! ```text
//! rudp recv <addr> [--out FILE] [options]
//! rudp send <file> <addr> [options]
//! rudp loopback [--mib N] [options]
//! rudp sim-goodput [--rtt-ms 40] [--rate-mbit 100] [--mib 4] [--seeds 3]
//! rudp sim-recover [--rtt-ms 100] [--window 100] [--mib 48]
//!
//! options: --loss P  --delay-ms D  --seed S       (the injector, each end)
//!          --cc reno|cubic|cubic-fc|fixed:BYTES   (default reno)
//!          --gbn  --mss N  --buffer BYTES  --rto-min-ms N  --conn N
//! ```

use std::collections::HashMap;
use std::net::{SocketAddr, UdpSocket};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use rudp::digest::fnv1a64;
use rudp::link::LinkConfig;
use rudp::sim::{FlowSpec, Sim};
use rudp::{Algorithm, Config, Injector, Rng, Time, recv_file, send_file};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rudp: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Positional arguments and `--name value` options (`--gbn` takes none).
struct Args {
    positional: Vec<String>,
    options: HashMap<String, String>,
}

impl Args {
    fn parse(args: &[String]) -> Result<Args, String> {
        let mut positional = Vec::new();
        let mut options = HashMap::new();
        let mut it = args.iter();
        while let Some(a) = it.next() {
            if let Some(name) = a.strip_prefix("--") {
                if name == "gbn" {
                    options.insert(name.to_owned(), "1".to_owned());
                } else {
                    let value = it.next().ok_or(format!("--{name} needs a value"))?;
                    options.insert(name.to_owned(), value.clone());
                }
            } else {
                positional.push(a.clone());
            }
        }
        Ok(Args {
            positional,
            options,
        })
    }

    fn number<T: std::str::FromStr>(&self, name: &str, default: T) -> Result<T, String> {
        match self.options.get(name) {
            None => Ok(default),
            Some(v) => v.parse().map_err(|_| format!("--{name} {v}: not a number")),
        }
    }

    fn config(&self) -> Result<Config, String> {
        let mut config = Config {
            // On a real path Linux's floor is the fair comparison (lesson
            // 2: `TCP_RTO_MIN`, 200 ms); RFC 6298's 1 s is the default of
            // the library.
            rto_min: Duration::from_millis(self.number("rto-min-ms", 200)?),
            ..Config::default()
        };
        config.conn = self.number("conn", config.conn)?;
        config.mss = self.number("mss", config.mss)?;
        config.recv_buffer = self.number("buffer", 4 << 20)?;
        config.sack = !self.options.contains_key("gbn");
        config.algorithm = algorithm(self.options.get("cc").map_or("reno", String::as_str))?;
        Ok(config)
    }

    fn injector(&self, side: u64) -> Result<Injector, String> {
        let loss: f64 = self.number("loss", 0.0)?;
        let delay = Duration::from_micros((self.number::<f64>("delay-ms", 0.0)? * 1e3) as u64);
        let seed: u64 = self.number("seed", 1)?;
        Ok(Injector::new(loss, delay, seed * 2 + side))
    }

    fn at(&self, i: usize, what: &str) -> Result<&str, String> {
        self.positional
            .get(i)
            .map(String::as_str)
            .ok_or(format!("missing {what}"))
    }
}

fn algorithm(name: &str) -> Result<Algorithm, String> {
    Ok(match name {
        "reno" => Algorithm::Reno,
        "cubic" => Algorithm::Cubic {
            fast_convergence: false,
        },
        "cubic-fc" => Algorithm::Cubic {
            fast_convergence: true,
        },
        other => match other.strip_prefix("fixed:") {
            Some(n) => Algorithm::Fixed(n.parse().map_err(|_| format!("--cc {other}"))?),
            None => {
                return Err(format!(
                    "--cc {other}: reno, cubic, cubic-fc or fixed:BYTES"
                ));
            }
        },
    })
}

fn run(args: &[String]) -> Result<(), String> {
    let Some((command, rest)) = args.split_first() else {
        return Err("a command: send, recv, loopback, sim-goodput or sim-recover".to_owned());
    };
    let args = Args::parse(rest)?;
    match command.as_str() {
        "send" => send(&args),
        "recv" => recv(&args),
        "loopback" => loopback(&args),
        "sim-goodput" => sim_goodput(&args),
        "sim-recover" => sim_recover(&args),
        other => Err(format!("unknown command {other}")),
    }
}

fn addr(text: &str) -> Result<SocketAddr, String> {
    text.parse()
        .map_err(|_| format!("{text}: not an address like 10.42.0.1:7000"))
}

#[allow(clippy::cast_precision_loss)]
fn mbit(bps: f64) -> String {
    format!("{:.1} Mb/s", bps / 1e6)
}

fn send(args: &Args) -> Result<(), String> {
    let path = args.at(0, "the file")?;
    let peer = addr(args.at(1, "the address")?)?;
    let data = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let config = args.config()?;
    let socket = UdpSocket::bind(if peer.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    })
    .map_err(|e| e.to_string())?;
    let mut injector = args.injector(0)?;
    let report =
        send_file(&socket, peer, &data, &config, &mut injector).map_err(|e| e.to_string())?;
    let s = report.sender.unwrap_or_default();
    println!(
        "sent {} bytes in {:.3} s: {}; digest {:016x}",
        report.bytes,
        report.elapsed.as_secs_f64(),
        mbit(report.goodput_bps()),
        fnv1a64(&data)
    );
    println!(
        "segments {}, resent {} ({} bytes), fast retransmits {}, timeouts {}, injected drops {}",
        s.segments,
        s.retransmits,
        s.retransmitted_bytes,
        s.fast_retransmits,
        s.timeouts,
        report.injected_drops
    );
    Ok(())
}

fn recv(args: &Args) -> Result<(), String> {
    let local = addr(args.at(0, "the address to listen on")?)?;
    let config = args.config()?;
    let socket = UdpSocket::bind(local).map_err(|e| format!("{local}: {e}"))?;
    let mut injector = args.injector(1)?;
    let (data, report) = recv_file(&socket, &config, &mut injector).map_err(|e| e.to_string())?;
    if let Some(out) = args.options.get("out") {
        std::fs::write(out, &data).map_err(|e| format!("{out}: {e}"))?;
    }
    println!(
        "received {} bytes in {:.3} s: {}; digest {:016x}",
        data.len(),
        report.elapsed.as_secs_f64(),
        mbit(report.goodput_bps()),
        fnv1a64(&data)
    );
    Ok(())
}

/// Both ends in one process over 127.0.0.1, with the injector on both.
fn loopback(args: &Args) -> Result<(), String> {
    let mib: usize = args.number("mib", 16)?;
    let config = args.config()?;
    let data = Rng::new(args.number("seed", 1)?).bytes(mib << 20);
    let rx = UdpSocket::bind("127.0.0.1:0").map_err(|e| format!("cannot bind 127.0.0.1: {e}"))?;
    let tx = UdpSocket::bind("127.0.0.1:0").map_err(|e| format!("cannot bind 127.0.0.1: {e}"))?;
    let peer = rx.local_addr().map_err(|e| e.to_string())?;
    let mut rx_injector = args.injector(1)?;
    let rx_config = config.clone();
    let receiver = thread::spawn(move || recv_file(&rx, &rx_config, &mut rx_injector));
    let mut tx_injector = args.injector(0)?;
    let begin = Instant::now();
    let sent = send_file(&tx, peer, &data, &config, &mut tx_injector).map_err(|e| e.to_string())?;
    let wall = begin.elapsed();
    let (got, _) = receiver
        .join()
        .map_err(|_| "the receiver panicked".to_owned())?
        .map_err(|e| e.to_string())?;
    let s = sent.sender.unwrap_or_default();
    println!(
        "loopback: {} MiB, loss {}, delay {} ms each way, {:?}: {} in {:.3} s",
        mib,
        args.number("loss", 0.0)?,
        args.number("delay-ms", 0.0)?,
        config.algorithm,
        mbit(sent.goodput_bps()),
        wall.as_secs_f64()
    );
    println!(
        "  resent {} bytes ({:.2}% of the file), fast retransmits {}, timeouts {}, data datagrams dropped {}; digests {}",
        s.retransmitted_bytes,
        100.0 * s.retransmitted_bytes as f64 / data.len().max(1) as f64,
        s.fast_retransmits,
        s.timeouts,
        sent.injected_drops,
        if fnv1a64(&got) == fnv1a64(&data) {
            "match"
        } else {
            "DIFFER"
        }
    );
    Ok(())
}

/// The Mathis model (Mathis, Semke, Mahdavi and Ott, 1997): bits a second
/// for one Reno flow, (MSS / RTT) × √(3/2) / √p, the constant for a
/// receiver that ACKs every segment, as this one does.
fn mathis_bps(mss: f64, rtt: f64, p: f64) -> f64 {
    mss * 8.0 / rtt * 1.5f64.sqrt() / p.sqrt()
}

#[allow(clippy::cast_precision_loss)]
fn sim_goodput(args: &Args) -> Result<(), String> {
    let rtt_ms: u64 = args.number("rtt-ms", 40)?;
    let rate_mbit: u64 = args.number("rate-mbit", 100)?;
    let mib: usize = args.number("mib", 4)?;
    let seeds: u64 = args.number("seeds", 3)?;
    let rate = rate_mbit * 1_000_000;
    let mss = 1_200;
    // A queue of one bandwidth-delay product.
    let bdp = (rate / 8 * rtt_ms / 1_000) as usize;
    println!(
        "simulator: {mib} MiB, {rate_mbit} Mb/s, RTT {rtt_ms} ms, queue {bdp} bytes, random loss on the data, ACKs not lost, {seeds} seeds"
    );
    println!(
        "{:>7}  {:>22}  {:>22}  {:>22}  {:>12}",
        "loss", "go-back-N + Reno", "SACK + Reno", "SACK + CUBIC", "Mathis"
    );
    let variants = [
        (false, Algorithm::Reno),
        (true, Algorithm::Reno),
        (
            true,
            Algorithm::Cubic {
                fast_convergence: false,
            },
        ),
    ];
    let data = Rng::new(7).bytes(mib << 20);
    for p in [0.0005, 0.001, 0.002, 0.005, 0.01, 0.02, 0.05] {
        let mut cells = Vec::new();
        for (sack, algorithm) in variants {
            let (mut bps, mut resent) = (0.0, 0.0);
            for seed in 0..seeds {
                let config = Config {
                    sack,
                    algorithm,
                    mss,
                    recv_buffer: 8 << 20,
                    rto_min: Duration::from_millis(200),
                    ..Config::default()
                };
                let forward = LinkConfig {
                    delay: Duration::from_millis(rtt_ms / 2),
                    rate: Some(rate),
                    queue: bdp,
                    loss: p,
                    seed: 100 + seed,
                    ..LinkConfig::default()
                };
                let reverse = LinkConfig::with_delay(Duration::from_millis(rtt_ms - rtt_ms / 2));
                let report =
                    rudp::transfer(&config, &data, forward, reverse, Time::from_secs(3_600));
                bps += report.goodput_bps(Time::ZERO).unwrap_or(0.0);
                resent += report.retransmitted_bytes as f64;
            }
            cells.push(format!(
                "{:>11} {:>5.2}% rtx",
                mbit(bps / seeds as f64),
                100.0 * resent / seeds as f64 / data.len() as f64
            ));
        }
        let model = mathis_bps(mss as f64, rtt_ms as f64 / 1e3, p).min(rate as f64);
        println!(
            "{:>7}  {:>22}  {:>22}  {:>22}  {:>12}",
            p,
            cells[0],
            cells[1],
            cells[2],
            mbit(model)
        );
    }
    println!(
        "Mathis: (MSS / RTT) x sqrt(3/2) / sqrt(p), MSS 1 200 bytes, the base RTT, at most the link's rate."
    );
    Ok(())
}

/// One flow over a fast link with one datagram dropped, traced.
fn traced(config: &Config, data: &[u8], rtt: Duration, drop: Option<u64>) -> rudp::FlowReport {
    let forward = LinkConfig {
        delay: rtt / 2,
        drop: drop.into_iter().collect(),
        ..LinkConfig::default()
    };
    let reverse = LinkConfig::with_delay(rtt - rtt / 2);
    let mut sim: Sim = Sim::new(forward, reverse);
    sim.trace_cwnd(true);
    sim.add_flow(FlowSpec::new(config.clone(), data.to_vec()));
    sim.run(Time::from_secs(600)).flows.remove(0)
}

#[allow(clippy::cast_precision_loss)]
fn sim_recover(args: &Args) -> Result<(), String> {
    let rtt_ms: u64 = args.number("rtt-ms", 100)?;
    let window: usize = args.number("window", 100)?;
    let mib: usize = args.number("mib", 48)?;
    let rtt = Duration::from_millis(rtt_ms);
    let mss = 1_200;
    let data = Rng::new(3).bytes(mib << 20);
    println!(
        "simulator: one datagram dropped when cwnd first reaches {window} segments, RTT {rtt_ms} ms, no rate limit, {mib} MiB"
    );
    for (name, algorithm) in [
        ("Reno", Algorithm::Reno),
        (
            "CUBIC",
            Algorithm::Cubic {
                fast_convergence: false,
            },
        ),
    ] {
        let config = Config {
            mss,
            algorithm,
            recv_buffer: 64 << 20,
            rto_min: Duration::from_millis(200),
            ..Config::default()
        };
        // First without a loss, to find the datagram sent when the
        // window first reaches the mark.
        let clean = traced(&config, &data, rtt, None);
        let reached = clean
            .cwnd
            .iter()
            .find(|(_, c)| *c >= window * mss)
            .map(|(t, _)| *t)
            .ok_or("the window never reached the mark: give more --mib")?;
        let index = clean
            .sends
            .iter()
            .position(|(t, _, _)| *t >= reached)
            .unwrap_or(0) as u64;
        let lossy = traced(&config, &data, rtt, Some(index));
        // The cut: the first time the window falls.
        let cut = lossy
            .cwnd
            .windows(2)
            .position(|w| w[1].1 < w[0].1)
            .ok_or("no loss was seen")?;
        let (_, before) = lossy.cwnd[cut];
        let (cut_at, _) = lossy.cwnd[cut + 1];
        // Fast recovery inflates the window for a while; the window after
        // the cut is its lowest once recovery has ended, and the regain
        // is counted from the cut to the first time after that lowest
        // point that the window is back where it was.
        let trace = &lossy.cwnd[cut + 1..];
        let (low_at, after) = trace
            .iter()
            .enumerate()
            .take_while(|(_, (t, _))| t.since(cut_at) < 2 * rtt)
            .map(|(i, (_, c))| (i, *c))
            .min_by_key(|&(i, c)| (c, i))
            .unwrap_or((0, before));
        let regained = trace[low_at..].iter().find(|(_, c)| *c >= before).copied();
        let w_max = before as f64 / mss as f64;
        let low = after as f64 / mss as f64;
        let prediction = if name == "Reno" {
            (w_max - low) * rtt.as_secs_f64()
        } else {
            rudp::cubic::k(w_max, low)
        };
        match regained {
            Some((t, _)) => println!(
                "{name:>5}: window {w_max:.0} segments before the cut, {low:.0} after; back to {w_max:.0} after {:.2} s (from the cut); model {:.2} s",
                t.since(cut_at).as_secs_f64(),
                prediction
            ),
            None => println!(
                "{name:>5}: window {w_max:.0} before the cut, {low:.0} after; not regained before the data ran out: give more --mib"
            ),
        }
    }
    println!(
        "model: Reno (W_max - W_after) round trips of one segment each; CUBIC K = cbrt((W_max - W_after) / 0.4)"
    );
    Ok(())
}
