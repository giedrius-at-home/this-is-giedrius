//! GIVEN: how a Redfish client asks for a resource. You do not write this
//! module.
//!
//! Your client in `redfish.rs` asks through this trait, so the same walk
//! runs against the simulated fleet's tree in memory (milestones 5 to 7)
//! and against a real HTTP service over a socket (milestone 8, where you
//! write the HTTP side in `http.rs`).

use std::fmt;

/// An answer to a GET: the HTTP status code and the body as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

/// Why a GET got no answer at all. (An answer with an error status, such
/// as 404, is a [`Response`], not one of these.)
#[derive(Debug)]
pub enum TransportError {
    /// No connection could be made, or it broke.
    Io(std::io::Error),
    /// Nothing came back within the client's timeout.
    Timeout,
    /// What came back is not HTTP as RFC 9112 writes it; the text says
    /// what was wrong.
    Protocol(String),
    /// The service refused the credentials (a login that failed).
    Unauthorized,
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransportError::Io(e) => write!(f, "i/o error: {e}"),
            TransportError::Timeout => write!(f, "timed out"),
            TransportError::Protocol(why) => write!(f, "not HTTP: {why}"),
            TransportError::Unauthorized => write!(f, "the credentials were refused"),
        }
    }
}

impl std::error::Error for TransportError {}

impl From<std::io::Error> for TransportError {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
                TransportError::Timeout
            }
            _ => TransportError::Io(e),
        }
    }
}

/// Something that answers GETs of a Redfish service's paths, such as
/// `/redfish/v1/Chassis`.
pub trait Transport {
    /// One GET of `path`. Each call is one request on the wire.
    ///
    /// # Errors
    ///
    /// When no answer came; see [`TransportError`].
    fn get(&mut self, path: &str) -> Result<Response, TransportError>;
}
