//! Milestone 8: the same client over a real socket.
//!
//! A BMC serves Redfish over HTTP/1.1 (on TLS; here plain TCP on
//! 127.0.0.1, which is enough to get the bytes right). What this module
//! must do, from RFC 9112 and RFC 9110:
//!
//! - **A request** is a request line `GET /redfish/v1/ HTTP/1.1`, header
//!   lines `Name: value`, an empty line, each ending in CRLF. HTTP/1.1
//!   requires `Host`.
//! - **A response** is a status line `HTTP/1.1 200 OK`, header lines,
//!   an empty line, then the body. Field names are case-insensitive.
//! - **Where the body ends** (RFC 9112 6.3): with `Transfer-Encoding:
//!   chunked`, at the last chunk, *whatever* `Content-Length` says (a
//!   message with both "ought to be handled as an error", and
//!   Transfer-Encoding wins); else after `Content-Length` bytes; else (a
//!   response) when the server closes the connection. A 204 or 304 has
//!   no body.
//! - **Chunked** (RFC 9112 7.1): each chunk is its size in hex, optional
//!   `;name=value` extensions, CRLF, that many bytes, CRLF; a last chunk
//!   of size 0 (one or more `0`s), then optional trailer fields, then an
//!   empty line.
//! - **Keep-alive**: HTTP/1.1 keeps the connection open after a response,
//!   so reading "to the end" waits forever; the client sends its next
//!   request on the same connection.
//! - **Basic authentication** (RFC 7617): `Authorization: Basic ` and the
//!   base64 (RFC 4648 section 4) of `user:password`.
//! - **Redfish sessions** (DSP0266): POST `{"UserName": ..., "Password":
//!   ...}` to the `Sessions` collection; the answer's `X-Auth-Token`
//!   header is sent as `X-Auth-Token` on every later request.

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use crate::json;
use crate::transport::{Response, Transport, TransportError};

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 of `bytes`, with `=` padding (RFC 4648 section 4).
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 0x3F) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// A response with its headers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// The first header named `name`, ignoring case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn protocol(why: impl Into<String>) -> TransportError {
    TransportError::Protocol(why.into())
}

/// One line up to CRLF (or LF), without it. An end of stream before any
/// byte is an error: the server closed the connection.
fn line<R: BufRead>(r: &mut R) -> Result<String, TransportError> {
    let mut bytes = Vec::new();
    let n = r.read_until(b'\n', &mut bytes)?;
    if n == 0 {
        return Err(protocol("connection closed"));
    }
    if bytes.last() != Some(&b'\n') {
        return Err(protocol("line cut short"));
    }
    bytes.pop();
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    String::from_utf8(bytes).map_err(|_| protocol("header not UTF-8"))
}

/// Reads one response from `r`, and no more: the next response on the
/// connection is left unread.
///
/// # Errors
///
/// [`TransportError::Protocol`] for a malformed status line, header,
/// length or chunk, or a connection closed before the body is whole;
/// [`TransportError::Io`] or `Timeout` from the reader.
pub fn read_response<R: BufRead>(r: &mut R) -> Result<HttpResponse, TransportError> {
    let status_line = line(r)?;
    let mut parts = status_line.splitn(3, ' ');
    let version = parts.next().unwrap_or("");
    if !version.starts_with("HTTP/1.") {
        return Err(protocol(format!("not a status line: {status_line}")));
    }
    let status: u16 = parts
        .next()
        .and_then(|s| s.parse().ok())
        .filter(|s| (100..1000).contains(s))
        .ok_or_else(|| protocol(format!("bad status: {status_line}")))?;
    let mut headers = Vec::new();
    loop {
        let l = line(r)?;
        if l.is_empty() {
            break;
        }
        let (name, value) = l
            .split_once(':')
            .ok_or_else(|| protocol(format!("bad header: {l}")))?;
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    let mut response = HttpResponse {
        status,
        headers,
        body: Vec::new(),
    };
    if status == 204 || status == 304 || status < 200 {
        return Ok(response);
    }
    let chunked = response
        .header("Transfer-Encoding")
        .and_then(|v| v.split(',').next_back())
        .is_some_and(|last| last.trim().eq_ignore_ascii_case("chunked"));
    if chunked {
        loop {
            let size_line = line(r)?;
            let size = size_line.split(';').next().unwrap_or("").trim();
            let size = usize::from_str_radix(size, 16)
                .map_err(|_| protocol(format!("bad chunk size: {size_line}")))?;
            if size == 0 {
                // Trailers, to the empty line.
                while !line(r)?.is_empty() {}
                break;
            }
            let start = response.body.len();
            response.body.resize(start + size, 0);
            r.read_exact(&mut response.body[start..])
                .map_err(|_| protocol("chunk cut short"))?;
            if !line(r)?.is_empty() {
                return Err(protocol("chunk longer than its size"));
            }
        }
    } else if let Some(length) = response.header("Content-Length") {
        let length: usize = length
            .parse()
            .map_err(|_| protocol(format!("bad Content-Length: {length}")))?;
        response.body.resize(length, 0);
        r.read_exact(&mut response.body)
            .map_err(|_| protocol("body cut short"))?;
    } else {
        r.read_to_end(&mut response.body)?;
    }
    Ok(response)
}

/// How to authenticate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Auth {
    Basic { user: String, password: String },
    Session { user: String, password: String },
}

/// A Redfish client over one kept-alive HTTP/1.1 connection.
pub struct HttpClient {
    addr: SocketAddr,
    auth: Auth,
    timeout: Duration,
    conn: Option<BufReader<TcpStream>>,
    token: Option<String>,
    connections: u32,
}

/// Where a session is created.
pub const SESSIONS: &str = "/redfish/v1/SessionService/Sessions";

impl HttpClient {
    /// A client for the service at `addr`; nothing is sent yet. Every
    /// read waits at most `timeout`.
    pub fn new(addr: SocketAddr, auth: Auth, timeout: Duration) -> HttpClient {
        HttpClient {
            addr,
            auth,
            timeout,
            conn: None,
            token: None,
            connections: 0,
        }
    }

    /// Connections opened so far.
    pub fn connections(&self) -> u32 {
        self.connections
    }

    fn connection(&mut self) -> Result<&mut BufReader<TcpStream>, TransportError> {
        if self.conn.is_none() {
            let stream = TcpStream::connect_timeout(&self.addr, self.timeout)?;
            stream.set_read_timeout(Some(self.timeout))?;
            stream.set_write_timeout(Some(self.timeout))?;
            self.connections += 1;
            self.conn = Some(BufReader::new(stream));
        }
        Ok(self.conn.as_mut().expect("just set"))
    }

    /// Sends one request and reads its response, opening a connection if
    /// there is none, and once more on a fresh connection if the kept one
    /// turns out closed.
    fn exchange(&mut self, request: &[u8]) -> Result<HttpResponse, TransportError> {
        for attempt in 0..2 {
            let conn = self.connection()?;
            let sent = conn.get_mut().write_all(request);
            let result = match sent {
                Ok(()) => read_response(conn),
                Err(e) => Err(e.into()),
            };
            match result {
                Ok(response) => {
                    if response
                        .header("Connection")
                        .is_some_and(|c| c.eq_ignore_ascii_case("close"))
                    {
                        self.conn = None;
                    }
                    return Ok(response);
                }
                Err(TransportError::Timeout) => {
                    self.conn = None;
                    return Err(TransportError::Timeout);
                }
                Err(e) => {
                    self.conn = None;
                    if attempt == 1 {
                        return Err(e);
                    }
                }
            }
        }
        Err(protocol("unreachable"))
    }

    fn host(&self) -> String {
        self.addr.to_string()
    }

    fn login(&mut self) -> Result<(), TransportError> {
        let Auth::Session { user, password } = &self.auth else {
            return Ok(());
        };
        let body = json::object([
            ("UserName", json::Value::from(user.as_str())),
            ("Password", json::Value::from(password.as_str())),
        ])
        .to_json();
        let request = format!(
            "POST {SESSIONS} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            self.host(),
            body.len()
        );
        let response = self.exchange(request.as_bytes())?;
        if response.status != 201 && response.status != 200 {
            return Err(TransportError::Unauthorized);
        }
        let token = response
            .header("X-Auth-Token")
            .ok_or_else(|| protocol("no X-Auth-Token"))?;
        self.token = Some(token.to_owned());
        Ok(())
    }
}

impl Transport for HttpClient {
    fn get(&mut self, path: &str) -> Result<Response, TransportError> {
        if matches!(self.auth, Auth::Session { .. }) && self.token.is_none() {
            self.login()?;
        }
        let credential = match (&self.auth, &self.token) {
            (Auth::Basic { user, password }, _) => format!(
                "Authorization: Basic {}\r\n",
                base64(format!("{user}:{password}").as_bytes())
            ),
            (Auth::Session { .. }, Some(token)) => format!("X-Auth-Token: {token}\r\n"),
            (Auth::Session { .. }, None) => String::new(),
        };
        let request = format!(
            "GET {path} HTTP/1.1\r\nHost: {}\r\nAccept: application/json\r\n{credential}\r\n",
            self.host()
        );
        let response = self.exchange(request.as_bytes())?;
        if response.status == 401 {
            return Err(TransportError::Unauthorized);
        }
        Ok(Response {
            status: response.status,
            body: String::from_utf8(response.body).map_err(|_| protocol("body not UTF-8"))?,
        })
    }
}
