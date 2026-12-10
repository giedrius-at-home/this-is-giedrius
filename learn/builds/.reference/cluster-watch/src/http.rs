//! Milestone 8: a scrape over HTTP/1.1, with `std::net::TcpStream`.
//!
//! Enough of HTTP/1.1 (RFC 9112) to fetch a page: a `GET` with a `Host`
//! header and `Connection: close`; a response read to its end, which is
//! given by `Content-Length`, or by `Transfer-Encoding: chunked` (chunks of
//! a hexadecimal size line, CRLF, the bytes, CRLF, until a chunk of size
//! 0, then optional trailer lines and an empty line), or else by the
//! server closing the connection. One timeout bounds the whole exchange,
//! connecting included: past it the scrape fails, as Prometheus's
//! `scrape_timeout` does.
//!
//! [`scrape`] then decides whether the answer is a page: status 200, and a
//! `Content-Type` that is the text format (`text/plain`, any parameters).
//! Prometheus 3 fails a scrape whose content type is missing or one it
//! does not know (`docs/migration.md` at v3.16.0) unless a fallback is
//! configured; this build does the same, without the fallback.
//!
//! Only `http://` URLs, with a host and an optional port (80 by default).

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use crate::cluster::ScrapeFailure;

/// A parsed `http://host:port/path`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub host: String,
    pub port: u16,
    /// Starts with `/`; `/` if the URL has none.
    pub path: String,
}

/// What went wrong with an exchange.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HttpError {
    BadUrl(String),
    Connect(String),
    Timeout,
    /// The response is not HTTP/1.1 as this module reads it.
    Malformed(String),
    Io(String),
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for HttpError {}

/// A response: status, headers in order, and the body (de-chunked).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    // Given in the starter.
    /// The first header with this name, compared without case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

// Given in the starter.
/// Parses `http://host[:port][/path]`.
pub fn parse_url(url: &str) -> Result<Url, HttpError> {
    let bad = || HttpError::BadUrl(url.to_owned());
    let rest = url.strip_prefix("http://").ok_or_else(bad)?;
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| bad())?),
        None => (authority, 80),
    };
    if host.is_empty() {
        return Err(bad());
    }
    Ok(Url {
        host: host.to_owned(),
        port,
        path: path.to_owned(),
    })
}

// Given in the starter.
/// The request [`get`] sends for `url`.
pub fn request(url: &Url) -> String {
    format!(
        "GET {} HTTP/1.1\r\nHost: {}:{}\r\nAccept: text/plain\r\nConnection: close\r\nUser-Agent: cluster-watch\r\n\r\n",
        url.path, url.host, url.port
    )
}

// Given in the starter.
/// Where the head of a response ends: the index just past `\r\n\r\n`.
fn head_end(bytes: &[u8]) -> Option<usize> {
    bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| p + 4)
}

// Given in the starter.
/// Whether `bytes` hold a complete response; `Err` if they cannot become
/// one.
fn complete(bytes: &[u8]) -> Result<bool, HttpError> {
    let Some(end) = head_end(bytes) else {
        return Ok(false);
    };
    let (status, headers) = parse_head(&bytes[..end])?;
    let body = &bytes[end..];
    let header = |name: &str| {
        headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
    };
    if status == 204 || status == 304 || (100..200).contains(&status) {
        return Ok(true);
    }
    if header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        return match decode_chunked(body) {
            Ok(_) => Ok(true),
            Err(HttpError::Malformed(m)) if m == "incomplete" => Ok(false),
            Err(e) => Err(e),
        };
    }
    if let Some(len) = header("content-length") {
        let len: usize = len
            .parse()
            .map_err(|_| HttpError::Malformed("Content-Length".to_owned()))?;
        return Ok(body.len() >= len);
    }
    Ok(false)
}

// Given in the starter.
fn parse_head(head: &[u8]) -> Result<(u16, Vec<(String, String)>), HttpError> {
    let text = std::str::from_utf8(head).map_err(|_| HttpError::Malformed("head".to_owned()))?;
    let mut lines = text.split("\r\n");
    let status_line = lines.next().unwrap_or_default();
    let mut parts = status_line.splitn(3, ' ');
    let version = parts.next().unwrap_or_default();
    if !version.starts_with("HTTP/1.") {
        return Err(HttpError::Malformed(format!("status line {status_line:?}")));
    }
    let status = parts
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|s| (100..600).contains(s))
        .ok_or_else(|| HttpError::Malformed(format!("status line {status_line:?}")))?;
    let mut headers = Vec::new();
    for line in lines.filter(|l| !l.is_empty()) {
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| HttpError::Malformed(format!("header {line:?}")))?;
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    Ok((status, headers))
}

// Given in the starter.
/// Parses a whole response (as read until the server closed or the length
/// was reached).
pub fn parse_response(bytes: &[u8]) -> Result<Response, HttpError> {
    let end = head_end(bytes).ok_or_else(|| HttpError::Malformed("no end of head".to_owned()))?;
    let (status, headers) = parse_head(&bytes[..end])?;
    let mut response = Response {
        status,
        headers,
        body: Vec::new(),
    };
    let body = &bytes[end..];
    if response
        .header("transfer-encoding")
        .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
    {
        response.body = decode_chunked(body)?;
    } else if let Some(len) = response.header("content-length") {
        let len: usize = len
            .parse()
            .map_err(|_| HttpError::Malformed("Content-Length".to_owned()))?;
        if body.len() < len {
            return Err(HttpError::Malformed(
                "body shorter than Content-Length".to_owned(),
            ));
        }
        response.body = body[..len].to_vec();
    } else {
        response.body = body.to_vec();
    }
    Ok(response)
}

// Given in the starter.
/// Decodes a chunked body. An error `Malformed("incomplete")` means more
/// bytes are needed; any other is a body that cannot be chunked.
pub fn decode_chunked(mut body: &[u8]) -> Result<Vec<u8>, HttpError> {
    let incomplete = || HttpError::Malformed("incomplete".to_owned());
    let mut out = Vec::new();
    loop {
        let line_end = body
            .windows(2)
            .position(|w| w == b"\r\n")
            .ok_or_else(incomplete)?;
        let line = std::str::from_utf8(&body[..line_end])
            .map_err(|_| HttpError::Malformed("chunk size".to_owned()))?;
        let size_text = line.split(';').next().unwrap_or_default().trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| HttpError::Malformed(format!("chunk size {size_text:?}")))?;
        body = &body[line_end + 2..];
        if size == 0 {
            // Trailer lines, then an empty line.
            loop {
                let end = body
                    .windows(2)
                    .position(|w| w == b"\r\n")
                    .ok_or_else(incomplete)?;
                body = &body[end + 2..];
                if end == 0 {
                    return Ok(out);
                }
            }
        }
        if body.len() < size + 2 {
            return Err(incomplete());
        }
        if &body[size..size + 2] != b"\r\n" {
            return Err(HttpError::Malformed(
                "chunk not followed by CRLF".to_owned(),
            ));
        }
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

/// Fetches `url` with a `GET`, all within `timeout`.
pub fn get(url: &str, timeout: Duration) -> Result<Response, HttpError> {
    let url = parse_url(url)?;
    let deadline = Instant::now() + timeout;
    let left = || {
        deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or(HttpError::Timeout)
    };
    let addrs: Vec<_> = (url.host.as_str(), url.port)
        .to_socket_addrs()
        .map_err(|e| HttpError::Connect(e.to_string()))?
        .collect();
    let addr = addrs
        .first()
        .ok_or_else(|| HttpError::Connect("no address".to_owned()))?;
    let mut stream = TcpStream::connect_timeout(addr, left()?).map_err(|e| {
        if e.kind() == std::io::ErrorKind::TimedOut {
            HttpError::Timeout
        } else {
            HttpError::Connect(e.to_string())
        }
    })?;
    stream
        .set_write_timeout(Some(left()?))
        .map_err(|e| HttpError::Io(e.to_string()))?;
    stream
        .write_all(request(&url).as_bytes())
        .map_err(|e| HttpError::Io(e.to_string()))?;
    let mut bytes = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        stream
            .set_read_timeout(Some(left()?))
            .map_err(|e| HttpError::Io(e.to_string()))?;
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                bytes.extend_from_slice(&buf[..n]);
                if complete(&bytes)? {
                    break;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Err(HttpError::Timeout);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(HttpError::Io(e.to_string())),
        }
    }
    parse_response(&bytes)
}

/// A scrape: [`get`], then status 200 and a `text/plain` content type, and
/// the body as UTF-8 text.
pub fn scrape(url: &str, timeout: Duration) -> Result<String, ScrapeFailure> {
    let response = get(url, timeout).map_err(|e| match e {
        HttpError::Timeout => ScrapeFailure::Timeout,
        HttpError::Connect(m) | HttpError::Io(m) => ScrapeFailure::Connection(m),
        e => ScrapeFailure::BadResponse(e.to_string()),
    })?;
    if response.status != 200 {
        return Err(ScrapeFailure::BadResponse(format!(
            "status {}",
            response.status
        )));
    }
    let content_type = response.header("content-type").unwrap_or_default();
    let media = content_type.split(';').next().unwrap_or_default().trim();
    if !media.eq_ignore_ascii_case("text/plain") {
        return Err(ScrapeFailure::BadResponse(format!(
            "content type {content_type:?}"
        )));
    }
    String::from_utf8(response.body)
        .map_err(|_| ScrapeFailure::BadResponse("the body is not UTF-8".to_owned()))
}
