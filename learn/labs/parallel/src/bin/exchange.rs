//! `exchange SIZE [--ordered]`: two peers, threads joined by one TCP
//! connection on 127.0.0.1, each send the other SIZE bytes (a number, or
//! with K or M for KiB or MiB). By default both write all of theirs first
//! and only then read. With `--ordered`, peer A writes then reads and peer
//! B reads then writes.
//!
//! The program keeps its own time limit: if neither peer has moved a byte
//! for 1 s, it reports how far each got, shuts the connection down (which
//! wakes both from their blocked calls) and exits with status 1.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::thread;
use std::time::{Duration, Instant};

use parallel_lab::pair;

const PIECE: usize = 64 * 1024;
const STALL: Duration = Duration::from_secs(1);

/// What a peer has handed to the kernel with `write`, and read back.
#[derive(Default)]
struct Progress {
    written: AtomicU64,
    read: AtomicU64,
}

fn write_all(s: &mut TcpStream, size: usize, byte: u8, p: &Progress) -> std::io::Result<()> {
    let piece = vec![byte; PIECE];
    let mut left = size;
    while left > 0 {
        let n = s.write(&piece[..left.min(PIECE)])?; // returns what the kernel took
        p.written.fetch_add(n as u64, Relaxed);
        left -= n;
    }
    Ok(())
}

fn read_all(s: &mut TcpStream, size: usize, byte: u8, p: &Progress) -> std::io::Result<()> {
    let mut buf = vec![0u8; PIECE];
    let mut left = size;
    while left > 0 {
        let n = s.read(&mut buf[..left.min(PIECE)])?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        assert!(
            buf[..n].iter().all(|&b| b == byte),
            "a byte from the wrong peer"
        );
        p.read.fetch_add(n as u64, Relaxed);
        left -= n;
    }
    Ok(())
}

fn parse_size(arg: &str) -> Option<usize> {
    let (digits, unit) = match arg.strip_suffix(['K', 'k']) {
        Some(d) => (d, 1024),
        None => match arg.strip_suffix(['M', 'm']) {
            Some(d) => (d, 1024 * 1024),
            None => (arg, 1),
        },
    };
    digits
        .parse::<usize>()
        .ok()
        .map(|n| n * unit)
        .filter(|&n| (1..=256 << 20).contains(&n))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(size) = args.get(1).and_then(|a| parse_size(a)) else {
        eprintln!("usage: exchange SIZE [--ordered]   (SIZE in bytes, or 64K, 4M; at most 256M)");
        std::process::exit(2);
    };
    let ordered = args.iter().any(|a| a == "--ordered");
    let order = if ordered {
        "A writes first, B reads first"
    } else {
        "both write first"
    };

    let (a, b) = pair().expect("cannot open the connection");
    let (a_watch, b_watch) = (a.try_clone().unwrap(), b.try_clone().unwrap());
    let (pa, pb) = (Progress::default(), Progress::default());
    let start = Instant::now();
    let hung = thread::scope(|s| {
        let peer_a = s.spawn(|| {
            let mut a = a;
            write_all(&mut a, size, b'A', &pa)?;
            read_all(&mut a, size, b'B', &pa)
        });
        let peer_b = s.spawn(|| {
            let mut b = b;
            if ordered {
                read_all(&mut b, size, b'A', &pb)?;
                write_all(&mut b, size, b'B', &pb)
            } else {
                write_all(&mut b, size, b'B', &pb)?;
                read_all(&mut b, size, b'A', &pb)
            }
        });
        // The watchdog: wake every 10 ms, and give up after 1 s without a byte.
        let moved = || [&pa, &pb].map(|p| p.written.load(Relaxed) + p.read.load(Relaxed));
        let (mut last, mut since) = (moved(), Instant::now());
        let mut hung = false;
        while !(peer_a.is_finished() && peer_b.is_finished()) {
            thread::sleep(Duration::from_millis(10));
            if moved() != last {
                (last, since) = (moved(), Instant::now());
            } else if since.elapsed() >= STALL {
                hung = true;
                let _ = a_watch.shutdown(Shutdown::Both);
                let _ = b_watch.shutdown(Shutdown::Both);
                break;
            }
        }
        let results = [peer_a.join().unwrap(), peer_b.join().unwrap()];
        if !hung {
            for r in results {
                r.expect("a peer failed");
            }
        }
        hung
    });
    let ms = start.elapsed().as_secs_f64() * 1e3;
    if hung {
        println!(
            "{size} bytes each way, {order}: no byte moved for 1 s; hung. \
             Peer A had handed {} bytes to the kernel and read {}; peer B had handed {} and read {}",
            pa.written.load(Relaxed),
            pa.read.load(Relaxed),
            pb.written.load(Relaxed),
            pb.read.load(Relaxed),
        );
        std::process::exit(1);
    }
    println!("{size} bytes each way, {order}: both peers finished in {ms:.0} ms");
}
