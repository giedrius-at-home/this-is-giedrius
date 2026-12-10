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
    todo!()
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
        todo!()
    }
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
    todo!()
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
        todo!()
    }

    /// Connections opened so far.
    pub fn connections(&self) -> u32 {
        todo!()
    }





}

impl Transport for HttpClient {
    fn get(&mut self, path: &str) -> Result<Response, TransportError> {
        todo!()
    }
}
