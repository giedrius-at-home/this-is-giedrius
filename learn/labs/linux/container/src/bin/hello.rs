//! A very small web server, to run as a service.
//!
//! ```text
//! hello 127.0.0.1:28080
//! ```
//!
//! It listens on the one address it is given and answers one request at a
//! time. Everything it has to say it writes to standard error, one line per
//! event, which is all a service needs to do to be logged.
//!
//! - `/`         answers `hello from pid N`
//! - `/bytes/64` answers 64 MiB of zeros, for timing a transfer
//! - `/crash`    exits with status 1 without answering, as a bug would
//! - `/quit`     exits with status 0 without answering
//!
//! Lessons: systemd and logs, networking.

use std::env;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process;
use std::time::Duration;

/// The most `/bytes/N` will send, in MiB.
const MOST_MIB: u64 = 1024;

fn main() {
    let address = env::args()
        .nth(1)
        .unwrap_or_else(|| "127.0.0.1:28080".to_owned());
    // bind() and listen(): from here on the kernel accepts connections to
    // this address and port, and to no other address of the machine.
    let listener = match TcpListener::bind(&address) {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("cannot listen on {address}: {error}");
            process::exit(1);
        }
    };
    eprintln!("listening on {address}, pid {}", process::id());
    for stream in listener.incoming() {
        let done = stream.and_then(answer);
        if let Err(error) = done {
            eprintln!("a request failed: {error}");
        }
    }
}

/// Reads one request from `stream` and answers it.
fn answer(mut stream: TcpStream) -> io::Result<()> {
    // A client that connects and says nothing must not hold the server up.
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let peer = stream.peer_addr()?;
    let path = requested(&stream)?;
    eprintln!("{peer} asked for {path}");
    match path.as_str() {
        "/crash" => {
            eprintln!("crashing, as asked");
            process::exit(1);
        }
        "/quit" => {
            eprintln!("leaving, as asked");
            process::exit(0);
        }
        _ => {}
    }
    let mib = path.strip_prefix("/bytes/").and_then(|n| n.parse().ok());
    if let Some(mib) = mib {
        return zeros(&mut stream, u64::min(mib, MOST_MIB));
    }
    let body = format!("hello from pid {}\n", process::id());
    head(&mut stream, "text/plain", body.len() as u64)?;
    stream.write_all(body.as_bytes())
}

/// The path of the request on `stream`: the middle word of its first line,
/// `GET /path HTTP/1.1`. The header lines after it are read and dropped.
fn requested(stream: &TcpStream) -> io::Result<String> {
    let mut lines = BufReader::new(stream).lines();
    let first = lines.next().transpose()?.unwrap_or_default();
    for line in lines {
        if line?.is_empty() {
            break;
        }
    }
    Ok(first.split_whitespace().nth(1).unwrap_or("/").to_owned())
}

/// The status line and the headers of an answer of `length` bytes.
fn head(stream: &mut TcpStream, kind: &str, length: u64) -> io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
    )
}

/// Answers with `mib` MiB of zeros, 64 KiB at a time.
fn zeros(stream: &mut TcpStream, mib: u64) -> io::Result<()> {
    let block = vec![0u8; 64 * 1024];
    head(stream, "application/octet-stream", mib * 1024 * 1024)?;
    for _ in 0..mib * 16 {
        stream.write_all(&block)?;
    }
    Ok(())
}
