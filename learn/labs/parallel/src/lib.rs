//! What the lab's programs share: the plate of the heat equation and its
//! Jacobi sweep, serial and on threads; and a link between two ranks over
//! TCP on 127.0.0.1, with a time limit on every read and write.

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use std::time::Duration;

/// The most threads (or ranks) any program of the lab starts.
pub const MAX_THREADS: usize = 32;

/// How long a rank waits on a link before it gives up and says so.
pub const LINK_LIMIT: Duration = Duration::from_secs(10);

/// A square plate of `n` × `n` cells: the top edge at 100, every other
/// cell at 0 (the plate of the lesson on scaling).
pub fn plate(n: usize) -> Vec<f64> {
    let mut g = vec![0.0; n * n];
    g[..n].fill(100.0);
    g
}

/// One Jacobi sweep of an `n` × `n` plate, on one thread: every inner cell
/// of `new` becomes the average of its four neighbours in `old`.
pub fn serial(old: &[f64], new: &mut [f64], n: usize) {
    for i in 1..n - 1 {
        for j in 1..n - 1 {
            new[i * n + j] = 0.25
                * (old[(i - 1) * n + j]
                    + old[(i + 1) * n + j]
                    + old[i * n + j - 1]
                    + old[i * n + j + 1]);
        }
    }
}

/// The same sweep on `threads` threads: the inner rows of `new` are cut
/// into strips with `chunks_mut`, one a thread, and every thread reads all
/// of `old`. The threads are started and joined on every call.
pub fn sweep(old: &[f64], new: &mut [f64], n: usize, threads: usize) {
    let inner = &mut new[n..n * (n - 1)]; // rows 1 to n - 2
    let rows_each = (n - 2).div_ceil(threads);
    thread::scope(|s| {
        for (part, rows) in inner.chunks_mut(rows_each * n).enumerate() {
            s.spawn(move || {
                for (k, row) in rows.chunks_mut(n).enumerate() {
                    let i = 1 + part * rows_each + k;
                    for j in 1..n - 1 {
                        row[j] = 0.25
                            * (old[(i - 1) * n + j]
                                + old[(i + 1) * n + j]
                                + old[i * n + j - 1]
                                + old[i * n + j + 1]);
                    }
                }
            });
        }
    });
}

/// `sweeps` sweeps of a fresh plate; 0 threads means the serial loop.
/// Returns the plate at the end.
pub fn solve(n: usize, sweeps: usize, threads: usize) -> Vec<f64> {
    let (mut a, mut b) = (plate(n), plate(n));
    for _ in 0..sweeps {
        if threads == 0 {
            serial(&a, &mut b, n);
        } else {
            sweep(&a, &mut b, n, threads);
        }
        std::mem::swap(&mut a, &mut b);
    }
    a
}

/// The sum of every cell, added in order from the first: the same plate
/// gives the same bits.
pub fn checksum(grid: &[f64]) -> f64 {
    grid.iter().sum()
}

/// Two ends of one TCP connection on 127.0.0.1, on a port the system
/// chose. Each end gives up on a read or a write after `LINK_LIMIT`.
pub fn pair() -> io::Result<(TcpStream, TcpStream)> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let a = TcpStream::connect(listener.local_addr()?)?;
    let (b, _) = listener.accept()?;
    for s in [&a, &b] {
        s.set_nodelay(true)?;
        s.set_read_timeout(Some(LINK_LIMIT))?;
        s.set_write_timeout(Some(LINK_LIMIT))?;
    }
    Ok((a, b))
}

/// Writes `values` as their little-endian bytes: 8 a value, no header,
/// since both ends know how many values a message holds.
pub fn send_f64s(s: &mut TcpStream, values: &[f64]) -> io::Result<()> {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    s.write_all(&bytes)
}

/// Reads exactly `values.len()` values written by `send_f64s`.
pub fn recv_f64s(s: &mut TcpStream, values: &mut [f64]) -> io::Result<()> {
    let mut bytes = vec![0u8; 8 * values.len()];
    s.read_exact(&mut bytes)?;
    for (v, b) in values.iter_mut().zip(bytes.chunks_exact(8)) {
        *v = f64::from_le_bytes(b.try_into().unwrap());
    }
    Ok(())
}

/// A whole number from the command line, or a message saying what was
/// wrong with it.
pub fn number(arg: Option<&String>, what: &str) -> Result<usize, String> {
    let arg = arg.ok_or(format!("missing {what}"))?;
    arg.parse()
        .map_err(|_| format!("{what}: not a whole number: {arg}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_give_the_serial_bits() {
        let want = solve(40, 30, 0);
        for threads in [1, 2, 3, 7, 50] {
            let got = solve(40, 30, threads);
            assert!(
                want.iter()
                    .zip(&got)
                    .all(|(a, b)| a.to_bits() == b.to_bits())
            );
        }
    }

    #[test]
    fn a_link_carries_the_bits() {
        let (mut a, mut b) = pair().unwrap();
        let sent = [1.0, -0.0, f64::MIN_POSITIVE, 1.0 / 3.0];
        send_f64s(&mut a, &sent).unwrap();
        let mut got = [0.0; 4];
        recv_f64s(&mut b, &mut got).unwrap();
        assert!(
            sent.iter()
                .zip(&got)
                .all(|(x, y)| x.to_bits() == y.to_bits())
        );
    }
}
