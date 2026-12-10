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
        todo!()
    }

    /// The value of the first query parameter called `name`, exactly.
    pub fn param(&self, name: &str) -> Option<&str> {
        todo!()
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
    todo!()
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
        todo!()
    }

    /// The same with one more header, after the others.
    pub fn with_header(mut self, name: &str, value: &str) -> Response {
        todo!()
    }

    /// The value of the first header called `name`, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        todo!()
    }

    /// The body as text, with any byte that is not UTF-8 replaced.
    pub fn text(&self) -> String {
        todo!()
    }

    /// Writes the whole response to `w`, exactly as above.
    pub fn write_to(&self, w: &mut impl Write) -> io::Result<()> {
        todo!()
    }
}

/// The reason phrase of RFC 9110 for each status this server sends:
/// 200, 400, 404, 405, 413, 429, 500 and 503; "Unknown" for others.
pub fn reason(status: u16) -> &'static str {
    todo!()
}

/// Reads one response from `r`: the status line `HTTP/1.x code reason`,
/// the headers, and the body by `Content-Length`, or to the end of the
/// stream without one. Its headers are all that came, `Content-Length`
/// and `Connection` included.
pub fn read_response(r: &mut impl BufRead) -> Result<Response, HttpError> {
    todo!()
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
    todo!()
}
