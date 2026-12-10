//! `ring RANKS LAPS`: RANKS ranks, each a thread, joined in a ring by TCP
//! connections on 127.0.0.1. Rank 0 adds one to a token and sends it to
//! rank 1; every other rank receives it from the rank before, adds one and
//! sends it on; rank RANKS - 1 sends it back to rank 0. Every read and
//! write gives up after 10 s, so the program ends even if a rank does not.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::thread;
use std::time::Instant;

use parallel_lab::{MAX_THREADS, number, pair};

/// One rank: receive from `prev`, add one, send to `next`, for `laps`
/// laps; rank 0 starts each lap, reports the first three and
/// times them all.
fn rank(
    r: usize,
    size: usize,
    laps: usize,
    mut prev: TcpStream,
    mut next: TcpStream,
) -> Result<(), String> {
    let mut buf = [0u8; 8];
    let mut token = 0u64;
    let start = Instant::now();
    for lap in 1..=laps {
        if r == 0 {
            token += 1;
            next.write_all(&token.to_le_bytes())
                .map_err(|e| format!("rank 0, send: {e}"))?;
            prev.read_exact(&mut buf)
                .map_err(|e| format!("rank 0, receive: {e}"))?;
            token = u64::from_le_bytes(buf);
            if lap <= 3 {
                println!(
                    "lap {lap}: token back at rank 0 from rank {}, value {token}",
                    size - 1
                );
            }
        } else {
            prev.read_exact(&mut buf)
                .map_err(|e| format!("rank {r}, receive: {e}"))?;
            token = u64::from_le_bytes(buf) + 1;
            next.write_all(&token.to_le_bytes())
                .map_err(|e| format!("rank {r}, send: {e}"))?;
        }
    }
    if r == 0 {
        let us = start.elapsed().as_secs_f64() * 1e6;
        let hops = laps * size;
        println!(
            "{hops} hops in {:.0} us: about {:.1} us a hop",
            us,
            us / hops as f64
        );
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let parsed = number(args.get(1), "RANKS").and_then(|p| Ok((p, number(args.get(2), "LAPS")?)));
    let (size, laps) = match parsed {
        Ok((p, l)) if (2..=MAX_THREADS).contains(&p) && l >= 1 => (p, l),
        Ok(_) => return usage(&format!("RANKS from 2 to {MAX_THREADS}, LAPS at least 1")),
        Err(e) => return usage(&e),
    };
    // Link k joins rank k (its sending end) to rank k + 1 (its receiving end).
    let mut sends = Vec::new();
    let mut recvs = Vec::new();
    for _ in 0..size {
        let (a, b) = pair().unwrap_or_else(|e| panic!("cannot open a link: {e}"));
        sends.push(a);
        recvs.push(b);
    }
    recvs.rotate_right(1); // now recvs[r] comes from rank r - 1
    let failed = thread::scope(|s| {
        let handles: Vec<_> = sends
            .into_iter()
            .zip(recvs)
            .enumerate()
            .map(|(r, (next, prev))| s.spawn(move || rank(r, size, laps, prev, next)))
            .collect();
        let mut failed = false;
        for h in handles {
            if let Err(e) = h.join().unwrap() {
                eprintln!("{e}");
                failed = true;
            }
        }
        failed
    });
    if failed {
        std::process::exit(1);
    }
}

fn usage(why: &str) {
    eprintln!("ring: {why}\nusage: ring RANKS LAPS");
    std::process::exit(2);
}
