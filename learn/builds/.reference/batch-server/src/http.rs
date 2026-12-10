//! Milestone 7, part one: just enough HTTP/1.1.
//!
//! One request on each connection, then the server closes it, as the
//! course's lab does; no chunked bodies, no keep-alive, no TLS. Enough
//! for `curl`, for a load generator, and for Prometheus to scrape
//! `/metrics`.
//!
//! **A request** (RFC 9112) is a request line, `METHOD target
//! HTTP/1.1`, then header lines `Name: value` up to an empty line, then
//! as many bytes of body as `Content-Length` says (none without it).
//! Lines end in CRLF; a bare LF is accepted too. Header names are
//! matched without regard to case, and values lose the spaces around
//! them. The target is a path with an optional query, `?a=1&b=2`, split
//! at `&` and the first `=` (a name without `=` has an empty value), and
//! not percent-decoded.
//!
//! What is refused: a connection closed before its first byte is
//! [`HttpError::Closed`]; a request line without three parts, a version
//! other than `HTTP/1.0` or `HTTP/1.1`, a header line without a colon, a
//! `Content-Length` that is not a number, a `Transfer-Encoding`, more
//! than [`MAX_HEADERS`] headers or a line longer than [`MAX_LINE`] bytes
//! is [`HttpError::Malformed`]; a body longer than [`MAX_BODY`] is
//! [`HttpError::TooLarge`], refused before it is read; a request cut
//! short anywhere is an error, never a request.
//!
//! **A response** is written as the status line, the response's own
//! headers in their order, then `Content-Length` and `Connection:
//! close`, an empty line and the body. Exactly:
//!
//! ```text
//! HTTP/1.1 503 Service Unavailable\r\n
//! Retry-After: 1\r\n
//! Content-Length: 5\r\n
//! Connection: close\r\n
//! \r\n
//! busy\n
//! ```

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// The longest line, its line ending included.
pub const MAX_LINE: usize = 8 * 1024;
/// The most header lines.
pub const MAX_HEADERS: usize = 64;
/// The longest body.
pub const MAX_BODY: usize = 64 * 1024;

/// A request as the server reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    /// The target before any `?`.
    pub path: String,
    /// The query's names and values, in order.
    pub query: Vec<(String, String)>,
    /// The headers' names as sent and values trimmed, in order.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpRequest {
    /// The value of the first header called `name`, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// The value of the first query parameter called `name`, exactly.
    pub fn param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Why no request or response was read.
#[derive(Debug)]
pub enum HttpError {
    /// The connection ended before the first byte.
    Closed,
    /// Not HTTP as this module reads it; the text says what.
    Malformed(String),
    /// A body longer than [`MAX_BODY`].
    TooLarge,
    /// The connection failed, or ended in the middle.
    Io(io::Error),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HttpError::Closed => f.write_str("the connection closed before a request"),
            HttpError::Malformed(what) => write!(f, "not HTTP: {what}"),
            HttpError::TooLarge => write!(f, "a body over {MAX_BODY} bytes"),
            HttpError::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for HttpError {}

impl From<io::Error> for HttpError {
    fn from(e: io::Error) -> HttpError {
        HttpError::Io(e)
    }
}

/// Reads one request from `r`, by the rules above.
pub fn read_request(r: &mut impl BufRead) -> Result<HttpRequest, HttpError> {
    let Some(line) = read_line(r)? else {
        return Err(HttpError::Closed);
    };
    let parts: Vec<&str> = line.split(' ').collect();
    let [method, target, version] = parts[..] else {
        return Err(HttpError::Malformed(format!("a request line {line:?}")));
    };
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(HttpError::Malformed(format!("the version {version:?}")));
    }
    if method.is_empty() || !target.starts_with('/') {
        return Err(HttpError::Malformed(format!("a request line {line:?}")));
    }
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, parse_query(query)),
        None => (target, Vec::new()),
    };
    let headers = read_headers(r)?;
    if find_header(&headers, "transfer-encoding").is_some() {
        return Err(HttpError::Malformed("a Transfer-Encoding".to_owned()));
    }
    let body = read_body(r, &headers, false)?;
    Ok(HttpRequest {
        method: method.to_owned(),
        path: path.to_owned(),
        query,
        headers,
        body,
    })
}

/// A response to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// Its own headers, without `Content-Length` and `Connection`.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// A response with no headers of its own.
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Response {
        Response {
            status,
            headers: Vec::new(),
            body: body.into(),
        }
    }

    /// The same with one more header, after the others.
    pub fn with_header(mut self, name: &str, value: &str) -> Response {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// The value of the first header called `name`, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// The body as text, with any byte that is not UTF-8 replaced.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// Writes the whole response to `w`, exactly as above.
    pub fn write_to(&self, w: &mut impl Write) -> io::Result<()> {
        let mut out = format!("HTTP/1.1 {} {}\r\n", self.status, reason(self.status));
        for (name, value) in &self.headers {
            out.push_str(&format!("{name}: {value}\r\n"));
        }
        out.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            self.body.len()
        ));
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(&self.body);
        w.write_all(&bytes)?;
        w.flush()
    }
}

/// The reason phrase of RFC 9110 for each status this server sends:
/// 200, 400, 404, 405, 413, 429, 500 and 503; "Unknown" for others.
pub fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Content Too Large",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

/// Reads one response from `r`: the status line `HTTP/1.x code reason`,
/// the headers, and the body by `Content-Length`, or to the end of the
/// stream without one. Its headers are all that came, `Content-Length`
/// and `Connection` included.
pub fn read_response(r: &mut impl BufRead) -> Result<Response, HttpError> {
    let Some(line) = read_line(r)? else {
        return Err(HttpError::Closed);
    };
    let mut parts = line.splitn(3, ' ');
    let (Some(version), Some(code)) = (parts.next(), parts.next()) else {
        return Err(HttpError::Malformed(format!("a status line {line:?}")));
    };
    let status = code
        .parse()
        .ok()
        .filter(|_| version.starts_with("HTTP/1."))
        .ok_or_else(|| HttpError::Malformed(format!("a status line {line:?}")))?;
    let headers = read_headers(r)?;
    let body = read_body(r, &headers, true)?;
    Ok(Response {
        status,
        headers,
        body,
    })
}

/// Sends one request to `addr` on a new connection, `Host`,
/// `Content-Length` and `Connection: close` among its headers, and reads
/// the response; every wait, to connect, write or read, is at most
/// `timeout`.
pub fn request(
    addr: SocketAddr,
    method: &str,
    target: &str,
    body: &[u8],
    timeout: Duration,
) -> Result<Response, HttpError> {
    let mut stream = TcpStream::connect_timeout(&addr, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let mut out = format!(
        "{method} {target} HTTP/1.1\r\nHost: {addr}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    stream.write_all(&out)?;
    read_response(&mut BufReader::new(stream))
}

/// A line without its ending; `None` at the end of the stream before
/// any byte.
fn read_line(r: &mut impl BufRead) -> Result<Option<String>, HttpError> {
    let mut bytes = Vec::new();
    r.by_ref()
        .take(MAX_LINE as u64 + 1)
        .read_until(b'\n', &mut bytes)?;
    if bytes.is_empty() {
        return Ok(None);
    }
    if bytes.last() != Some(&b'\n') {
        return Err(if bytes.len() > MAX_LINE {
            HttpError::Malformed("a line too long".to_owned())
        } else {
            HttpError::Io(io::ErrorKind::UnexpectedEof.into())
        });
    }
    bytes.pop();
    if bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| HttpError::Malformed("a line that is not UTF-8".to_owned()))
}

/// Header lines up to the empty one.
fn read_headers(r: &mut impl BufRead) -> Result<Vec<(String, String)>, HttpError> {
    let mut headers = Vec::new();
    loop {
        let line = read_line(r)?.ok_or(HttpError::Io(io::ErrorKind::UnexpectedEof.into()))?;
        if line.is_empty() {
            return Ok(headers);
        }
        if headers.len() == MAX_HEADERS {
            return Err(HttpError::Malformed("too many headers".to_owned()));
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| HttpError::Malformed(format!("a header line {line:?}")))?;
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
}

/// The body by `Content-Length`; without one, nothing, or for a response
/// (`to_end`) the rest of the stream.
fn read_body(
    r: &mut impl BufRead,
    headers: &[(String, String)],
    to_end: bool,
) -> Result<Vec<u8>, HttpError> {
    let mut body = Vec::new();
    match find_header(headers, "content-length") {
        Some(length) => {
            let length: usize = length
                .parse()
                .map_err(|_| HttpError::Malformed(format!("a Content-Length {length:?}")))?;
            if length > MAX_BODY {
                return Err(HttpError::TooLarge);
            }
            body.resize(length, 0);
            r.read_exact(&mut body)?;
        }
        None if to_end => {
            r.take(MAX_BODY as u64 + 1).read_to_end(&mut body)?;
            if body.len() > MAX_BODY {
                return Err(HttpError::TooLarge);
            }
        }
        None => {}
    }
    Ok(body)
}

fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| match pair.split_once('=') {
            Some((name, value)) => (name.to_owned(), value.to_owned()),
            None => (pair.to_owned(), String::new()),
        })
        .collect()
}

fn find_header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}
