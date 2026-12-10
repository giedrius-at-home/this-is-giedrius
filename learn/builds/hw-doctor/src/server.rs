//! GIVEN: a small Redfish service over HTTP/1.1, for milestone 8's
//! tests. You do not write this module.
//!
//! [`serve`] binds 127.0.0.1 on a port the system picks (never another
//! address), and answers GETs from a [`Tree`] on a thread of its own, one
//! thread a connection, until the [`Service`] is dropped. It keeps every
//! connection open after a response (HTTP/1.1's default) unless the
//! request says `Connection: close`, so a client that reads to the end of
//! the stream waits until its timeout.
//!
//! It checks credentials: `Authorization: Basic` with the user and
//! password given, or an `X-Auth-Token` it handed out when the same user
//! and password were POSTed to the `Sessions` collection as JSON. Anything
//! else is 401. Its [`Options`] can send bodies chunked (with a chunk
//! extension and a trailer, both allowed), send both `Content-Length`
//! and `Transfer-Encoding` (Transfer-Encoding is the one that counts),
//! say `Connection: close` and answer nothing more on that connection,
//! close the connection after every response without saying so, or never
//! answer at all.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::fleet::Tree;
use crate::json;

/// Where a session is created.
const SESSIONS: &str = "/redfish/v1/SessionService/Sessions";

/// How the service misbehaves, or does not.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Send every body chunked, in pieces of this many bytes.
    pub chunked: Option<usize>,
    /// With `chunked`, also send a `Content-Length` that is wrong.
    pub conflicting_length: bool,
    /// Read requests and never answer.
    pub silent: bool,
    /// Answer every request with `Connection: close`, then read nothing
    /// more and close a second later.
    pub announce_close: bool,
    /// Close the connection after every response without saying so, as a
    /// server may whose idle timeout is short.
    pub drop_after: bool,
}

struct Shared {
    tree: Tree,
    user: String,
    password: String,
    options: Options,
    tokens: Mutex<Vec<String>>,
    stop: AtomicBool,
    connections: AtomicU32,
    requests: AtomicU32,
}

/// A running service. Dropping it stops it.
pub struct Service {
    addr: SocketAddr,
    shared: Arc<Shared>,
    accept: Option<JoinHandle<()>>,
}

/// Starts a service for `tree` on 127.0.0.1.
///
/// # Errors
///
/// When 127.0.0.1 cannot be bound (the tests then skip).
pub fn serve(tree: Tree, user: &str, password: &str, options: Options) -> std::io::Result<Service> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let addr = listener.local_addr()?;
    let shared = Arc::new(Shared {
        tree,
        user: user.to_owned(),
        password: password.to_owned(),
        options,
        tokens: Mutex::default(),
        stop: AtomicBool::new(false),
        connections: AtomicU32::new(0),
        requests: AtomicU32::new(0),
    });
    let s = Arc::clone(&shared);
    let accept = thread::spawn(move || {
        while !s.stop.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _)) => {
                    s.connections.fetch_add(1, Ordering::Relaxed);
                    let s = Arc::clone(&s);
                    thread::spawn(move || {
                        let _ = handle(&s, stream);
                    });
                }
                Err(_) => thread::sleep(Duration::from_millis(2)),
            }
        }
    });
    Ok(Service {
        addr,
        shared,
        accept: Some(accept),
    })
}

impl Service {
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Connections accepted so far.
    pub fn connections(&self) -> u32 {
        self.shared.connections.load(Ordering::Relaxed)
    }

    /// Requests read so far (GETs and POSTs).
    pub fn requests(&self) -> u32 {
        self.shared.requests.load(Ordering::Relaxed)
    }

    /// The tree, with its GET counts.
    pub fn tree(&self) -> &Tree {
        &self.shared.tree
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(h) = self.accept.take() {
            let _ = h.join();
        }
    }
}

fn handle(s: &Shared, stream: TcpStream) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    while !s.stop.load(Ordering::Relaxed) {
        let mut request_line = String::new();
        match reader.read_line(&mut request_line) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(e) => return Err(e),
        }
        let mut headers = Vec::new();
        loop {
            let mut l = String::new();
            if reader.read_line(&mut l)? == 0 {
                return Ok(());
            }
            let l = l.trim_end();
            if l.is_empty() {
                break;
            }
            if let Some((n, v)) = l.split_once(':') {
                headers.push((n.trim().to_ascii_lowercase(), v.trim().to_owned()));
            }
        }
        s.requests.fetch_add(1, Ordering::Relaxed);
        let header = |name: &str| {
            headers
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.as_str())
        };
        let mut body = vec![
            0;
            header("content-length")
                .and_then(|n| n.parse().ok())
                .unwrap_or(0)
        ];
        reader.read_exact(&mut body)?;
        if s.options.silent {
            continue;
        }
        let mut parts = request_line.split_whitespace();
        let method = parts.next().unwrap_or("");
        let path = parts.next().unwrap_or("");
        let close = s.options.announce_close
            || header("connection").is_some_and(|c| c.eq_ignore_ascii_case("close"));

        let basic = format!(
            "Basic {}",
            encode(format!("{}:{}", s.user, s.password).as_bytes())
        );
        let authorized = header("authorization") == Some(basic.as_str())
            || header("x-auth-token").is_some_and(|t| {
                s.tokens
                    .lock()
                    .map(|tokens| tokens.iter().any(|k| k == t))
                    .unwrap_or(false)
            });
        let (status, extra, text) = if method == "POST" && path == SESSIONS {
            let given = std::str::from_utf8(&body)
                .ok()
                .and_then(|b| json::parse(b).ok());
            let field = |k: &str| {
                given
                    .as_ref()
                    .and_then(|g| g.get(k))
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
            };
            if field("UserName").as_deref() == Some(s.user.as_str())
                && field("Password").as_deref() == Some(s.password.as_str())
            {
                let token = {
                    let mut tokens = s.tokens.lock().map_err(|_| std::io::ErrorKind::Other)?;
                    let token = format!("token-{:08x}", 0x5eed_0000 + tokens.len());
                    tokens.push(token.clone());
                    token
                };
                (
                    201,
                    format!("X-Auth-Token: {token}\r\nLocation: {}/1\r\n", SESSIONS),
                    "{}".to_owned(),
                )
            } else {
                (401, String::new(), unauthorized())
            }
        } else if method != "GET" {
            (405, String::new(), "{}".to_owned())
        } else if !authorized {
            (401, String::new(), unauthorized())
        } else {
            let r = s.tree.serve(path);
            (r.status, String::new(), r.body)
        };
        let reason = match status {
            200 => "OK",
            201 => "Created",
            401 => "Unauthorized",
            404 => "Not Found",
            _ => "Method Not Allowed",
        };
        let mut out =
            format!("HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\n{extra}");
        if close {
            out.push_str("Connection: close\r\n");
        }
        match s.options.chunked {
            Some(size) => {
                if s.options.conflicting_length {
                    out.push_str(&format!("Content-Length: {}\r\n", text.len() / 2));
                }
                out.push_str("Transfer-Encoding: chunked\r\n\r\n");
                for (i, piece) in text.as_bytes().chunks(size.max(1)).enumerate() {
                    if i == 1 {
                        out.push_str(&format!("{:X};note=\"second\"\r\n", piece.len()));
                    } else {
                        out.push_str(&format!("{:x}\r\n", piece.len()));
                    }
                    out.push_str(std::str::from_utf8(piece).unwrap_or(""));
                    out.push_str("\r\n");
                }
                out.push_str("0\r\nX-Served-By: model\r\n\r\n");
            }
            None => {
                out.push_str(&format!("Content-Length: {}\r\n\r\n{text}", text.len()));
            }
        }
        writer.write_all(out.as_bytes())?;
        writer.flush()?;
        if s.options.announce_close {
            // Read nothing more, and close a second later: a client that
            // sends its next request here waits for an answer that never
            // comes (RFC 9112 9.6: it must not send one).
            thread::sleep(Duration::from_secs(1));
            return Ok(());
        }
        if close || s.options.drop_after {
            return Ok(());
        }
    }
    Ok(())
}

fn unauthorized() -> String {
    json::object([(
        "error",
        json::object([(
            "code",
            json::Value::from("Base.1.24.0.InsufficientPrivilege"),
        )]),
    )])
    .to_json()
}

/// Base64, the server's own copy (the client's is yours to write).
fn encode(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut n = 0u32;
        for (i, b) in chunk.iter().enumerate() {
            n |= u32::from(*b) << (16 - 8 * i);
        }
        for i in 0..4 {
            out.push(if i <= chunk.len() {
                char::from(A[((n >> (18 - 6 * i)) & 0x3F) as usize])
            } else {
                '='
            });
        }
    }
    out
}
