//! What the lab's two programs share: a little HTTP/1.1 (one request on
//! each connection, then close), the batcher's rule for taking a batch off
//! the queue, percentiles, and the parsing of `--flag value` options.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// How long either side waits on a socket before it gives up.
pub const SOCKET_LIMIT: Duration = Duration::from_secs(10);

/// The stack of every connection thread: they only parse a few lines and
/// wait, so 64 KiB is plenty, and a few hundred of them stay small.
pub const SMALL_STACK: usize = 64 * 1024;

/// A request as the server reads it: the method, the path and the body.
#[derive(Debug, PartialEq)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub body: Vec<u8>,
}

/// Reads one request: the request line, the headers up to the blank line,
/// and as many body bytes as `Content-Length` says.
pub fn read_request(r: impl Read) -> io::Result<Request> {
    let mut r = BufReader::new(r);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (Some(method), Some(path)) = (parts.next(), parts.next()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "no request line",
        ));
    };
    let (method, path) = (method.to_string(), path.to_string());
    let mut length = 0;
    loop {
        line.clear();
        if r.read_line(&mut line)? == 0 || line.trim_end().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
    let mut body = vec![0; length.min(1 << 20)];
    r.read_exact(&mut body)?;
    Ok(Request { method, path, body })
}

/// The reason phrase of each status the server sends.
pub fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        404 => "Not Found",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

/// Writes a whole response; a refusal says when to come back.
pub fn respond(mut w: impl Write, status: u16, body: &str) -> io::Result<()> {
    let retry = if status == 429 {
        "Retry-After: 1\r\n"
    } else {
        ""
    };
    write!(
        w,
        "HTTP/1.1 {status} {}\r\n{retry}Content-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        reason(status),
        body.len()
    )
}

/// Sends `POST path` with `body` to `addr` and returns the status of the
/// answer, after reading it to the end.
pub fn post(addr: &str, path: &str, body: &str) -> io::Result<u16> {
    let mut s = TcpStream::connect(addr)?;
    s.set_read_timeout(Some(SOCKET_LIMIT))?;
    s.set_write_timeout(Some(SOCKET_LIMIT))?;
    write!(
        s,
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    let mut answer = String::new();
    s.read_to_string(&mut answer)?;
    answer
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no status line"))
}

/// Takes the next batch off the front of `queue`, in order of arrival:
/// up to `max_batch` requests that have not waited longer than `deadline`
/// (`None`: no deadline). Expired requests met on the way are taken off
/// too, and returned apart, so that they never reach the model.
pub fn take_batch<T>(
    queue: &mut VecDeque<(Instant, T)>,
    max_batch: usize,
    deadline: Option<Duration>,
    now: Instant,
) -> (Vec<T>, Vec<T>) {
    let (mut batch, mut expired) = (Vec::new(), Vec::new());
    while batch.len() < max_batch {
        let Some((arrived, job)) = queue.pop_front() else {
            break;
        };
        match deadline {
            Some(d) if now.duration_since(arrived) > d => expired.push(job),
            _ => batch.push(job),
        }
    }
    (batch, expired)
}

/// The `q`-th percentile (0 to 100) of sorted values, by nearest rank: the
/// smallest value with at least q% of all values at or under it.
pub fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let rank = (q / 100.0 * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

/// The value after `--name` in `args`, parsed, or `default`.
pub fn flag<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, String> {
    match args.iter().position(|a| a == name) {
        None => Ok(default),
        Some(i) => args
            .get(i + 1)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| format!("{name} needs a number")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_to_its_body() {
        let raw = b"POST /generate HTTP/1.1\r\nHost: x\r\ncontent-length: 5\r\n\r\nHallo";
        let req = read_request(&raw[..]).unwrap();
        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/generate");
        assert_eq!(req.body, b"Hallo");
        let mut out = Vec::new();
        respond(&mut out, 429, "full\n").unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(out.starts_with("HTTP/1.1 429 Too Many Requests\r\nRetry-After: 1\r\n"));
        assert!(out.ends_with("Content-Length: 5\r\nConnection: close\r\n\r\nfull\n"));
    }

    #[test]
    fn a_batch_takes_the_oldest_and_drops_the_expired() {
        let t = Instant::now();
        let ms = Duration::from_millis;
        let mut q: VecDeque<_> = (0..5u64).map(|i| (t + ms(10 * i), i)).collect();
        // At t + 45 ms, with a deadline of 30 ms, requests 0 (45 ms old)
        // and 1 (35 ms) have expired; 2, 3 and 4 are taken, at most 3.
        let (batch, expired) = take_batch(&mut q, 3, Some(ms(30)), t + ms(45));
        assert_eq!((batch, expired), (vec![2, 3, 4], vec![0, 1]));
        assert!(q.is_empty());
        let mut q: VecDeque<_> = (0..5u64).map(|i| (t, i)).collect();
        let (batch, expired) = take_batch(&mut q, 1, None, t + ms(1000));
        assert_eq!((batch, expired), (vec![0], vec![]));
        assert_eq!(q.len(), 4);
    }

    #[test]
    fn percentiles_by_nearest_rank() {
        let v: Vec<f64> = (1..=200).map(f64::from).collect();
        assert_eq!(percentile(&v, 50.0), 100.0);
        assert_eq!(percentile(&v, 99.0), 198.0);
        assert_eq!(percentile(&v, 100.0), 200.0);
        assert_eq!(percentile(&[7.0], 99.0), 7.0);
    }
}
