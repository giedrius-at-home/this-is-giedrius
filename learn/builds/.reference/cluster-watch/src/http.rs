//! Milestone 8: a scrape over HTTP/1.1, with `std::net::TcpStream`.
//!
//! Enough of HTTP/1.1 (RFC 9112) to fetch a page: a `GET` with a `Host`
//! header and `Connection: close`, and a response read to its end. The
//! framing is given, and follows RFC 9112 6.3 in its order: interim `1xx`
//! responses before the final one are skipped (RFC 9110 15.2); a 204 or
//! 304 has no body; with `Transfer-Encoding` (an error in HTTP/1.0), the
//! body is chunked if the last coding is `chunked` (chunks of a size line
//! of `1*HEXDIG`, CRLF, the bytes, CRLF, until a chunk of size 0, then
//! optional trailer lines and an empty line) and otherwise ends when the
//! server closes the connection, whatever `Content-Length` says; else
//! `Content-Length`, `1*DIGIT` with no sign, its values all the same
//! number (repeated or listed); else the close. A header line that starts
//! with a space or a tab continues the field before it (`obs-fold`,
//! replaced by a space, RFC 9112 5.2). Codings other than `chunked` are
//! decoded: [`request`] asks for none (`Accept-Encoding: identity`; a
//! request without the field accepts any coding, RFC 9110 12.5.3), and a
//! gzipped page fails the scrape as not UTF-8 or not a page.
//!
//! You write [`get`]: one timeout bounds the whole exchange, connecting
//! included: past it the scrape fails, as Prometheus's `scrape_timeout`
//! does.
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
        "GET {} HTTP/1.1\r\nHost: {}:{}\r\nAccept: text/plain\r\nAccept-Encoding: identity\r\nConnection: close\r\nUser-Agent: cluster-watch\r\n\r\n",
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
/// A response's status line and header fields.
struct Head {
    /// `HTTP/1.0`, which cannot use `Transfer-Encoding`.
    http10: bool,
    status: u16,
    headers: Vec<(String, String)>,
}

// Given in the starter.
/// Where a response's body ends (RFC 9112 6.3).
enum Framing {
    /// A 204 or 304: no body.
    Empty,
    /// `Transfer-Encoding` whose last coding is `chunked`: at the last chunk.
    Chunked,
    /// `Content-Length` bytes.
    Length(usize),
    /// When the server closes the connection.
    Close,
}

// Given in the starter.
/// The final response's head in `bytes` and where its body starts, after
/// any interim `1xx` responses (RFC 9110 15.2), which have no body and are
/// skipped; `None` if its head has not all arrived.
fn final_head(bytes: &[u8]) -> Result<Option<(Head, usize)>, HttpError> {
    let mut start = 0;
    loop {
        let Some(end) = head_end(&bytes[start..]) else {
            return Ok(None);
        };
        let head = parse_head(&bytes[start..start + end])?;
        start += end;
        if !(100..200).contains(&head.status) {
            return Ok(Some((head, start)));
        }
    }
}

// Given in the starter.
/// Every value of the fields named `name`, repeated fields and comma
/// lists alike.
fn field_values<'a>(head: &'a Head, name: &str) -> Vec<&'a str> {
    head.headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case(name))
        .flat_map(|(_, v)| v.split(','))
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .collect()
}

// Given in the starter.
/// `1*DIGIT` (or `1*HEXDIG`) and nothing else: no sign, no blank.
fn digits(text: &str, radix: u32) -> Option<usize> {
    if text.is_empty() || !text.chars().all(|c| c.is_digit(radix)) {
        return None;
    }
    usize::from_str_radix(text, radix).ok()
}

// Given in the starter.
/// RFC 9112 6.3, in its order: no body for a 204 or 304; with
/// `Transfer-Encoding` (an error in HTTP/1.0), chunked if its last coding
/// is `chunked`, else to the close, whatever `Content-Length` says; then
/// `Content-Length`, whose values must all be the same number; else to the
/// close.
fn framing(head: &Head) -> Result<Framing, HttpError> {
    if head.status == 204 || head.status == 304 {
        return Ok(Framing::Empty);
    }
    let codings = field_values(head, "transfer-encoding");
    if let Some(last) = codings.last() {
        if head.http10 {
            return Err(HttpError::Malformed(
                "HTTP/1.0 with Transfer-Encoding".to_owned(),
            ));
        }
        return Ok(if last.eq_ignore_ascii_case("chunked") {
            Framing::Chunked
        } else {
            Framing::Close
        });
    }
    let lengths = field_values(head, "content-length");
    let Some(first) = lengths.first() else {
        return Ok(Framing::Close);
    };
    let bad = |what: &str| HttpError::Malformed(format!("Content-Length {what}"));
    let length = digits(first, 10).ok_or_else(|| bad(first))?;
    if lengths.iter().any(|l| digits(l, 10) != Some(length)) {
        return Err(bad("values differ"));
    }
    Ok(Framing::Length(length))
}

// Given in the starter.
/// Whether `bytes` hold a complete response; `Err` if they cannot become
/// one.
fn complete(bytes: &[u8]) -> Result<bool, HttpError> {
    let Some((head, start)) = final_head(bytes)? else {
        return Ok(false);
    };
    let body = &bytes[start..];
    match framing(&head)? {
        Framing::Empty => Ok(true),
        Framing::Chunked => match decode_chunked(body) {
            Ok(_) => Ok(true),
            Err(HttpError::Malformed(m)) if m == "incomplete" => Ok(false),
            Err(e) => Err(e),
        },
        Framing::Length(n) => Ok(body.len() >= n),
        Framing::Close => Ok(false),
    }
}

// Given in the starter.
/// The status line and the header fields. A line that starts with a space
/// or a tab continues the field before it (`obs-fold`), which a client
/// replaces with a space (RFC 9112 5.2).
fn parse_head(head: &[u8]) -> Result<Head, HttpError> {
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
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in lines.filter(|l| !l.is_empty()) {
        if line.starts_with([' ', '\t']) {
            let (_, value) = headers
                .last_mut()
                .ok_or_else(|| HttpError::Malformed(format!("a folded line first: {line:?}")))?;
            value.push(' ');
            value.push_str(line.trim());
            continue;
        }
        let (name, value) = line
            .split_once(':')
            .ok_or_else(|| HttpError::Malformed(format!("header {line:?}")))?;
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    Ok(Head {
        http10: version == "HTTP/1.0",
        status,
        headers,
    })
}

// Given in the starter.
/// Parses a whole response (as read until the server closed or the
/// response was complete), after any interim responses.
pub fn parse_response(bytes: &[u8]) -> Result<Response, HttpError> {
    let (head, start) =
        final_head(bytes)?.ok_or_else(|| HttpError::Malformed("no end of head".to_owned()))?;
    let body = &bytes[start..];
    let body = match framing(&head)? {
        Framing::Empty => Vec::new(),
        Framing::Chunked => decode_chunked(body)?,
        Framing::Length(n) => {
            if body.len() < n {
                return Err(HttpError::Malformed(
                    "body shorter than Content-Length".to_owned(),
                ));
            }
            body[..n].to_vec()
        }
        Framing::Close => body.to_vec(),
    };
    Ok(Response {
        status: head.status,
        headers: head.headers,
        body,
    })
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
        let size = digits(size_text, 16)
            .ok_or_else(|| HttpError::Malformed(format!("chunk size {size_text:?}")))?;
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
        if body.len() < size.saturating_add(2) {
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
