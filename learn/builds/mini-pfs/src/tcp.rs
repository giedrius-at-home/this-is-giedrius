//! Part two (optional, not graded): your servers and client over real TCP
//! sockets, with the frames of milestone 1.
//!
//! A connection carries frames one after the other, each exactly as
//! [`encode`] makes it: the 8-byte header, then the body its length gives.
//! A server reads a request, answers it, and reads the next, until the
//! client closes the connection. A frame that does not decode is an
//! [`io::ErrorKind::InvalidData`] error: the server stops serving that
//! connection, since it can no longer trust where the next frame starts.
//!
//! Time on a socket is real, so a storage server here is called with
//! `Time::ZERO` and its disk's times mean nothing: what this part shows is
//! that the same state machines, tested in virtual time, run unchanged
//! over the network.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::TcpStream;

use crate::client::{Answer, Client, Op, Reply, Step, TargetState};
use crate::network::Addr;
use crate::wire::{FsError, HEADER_LEN, MAX_BODY, Msg, decode, encode};

/// The next frame on a stream, or `None` if the stream ended cleanly
/// before one began. A stream that ends inside a frame is
/// [`io::ErrorKind::UnexpectedEof`]; a length over [`MAX_BODY`] is
/// [`io::ErrorKind::InvalidData`], before reading the body.
pub fn read_frame(stream: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    todo!()
}

/// Serves one connection: each request through `handler`, each reply
/// written back, until the client closes it.
pub fn serve(mut stream: TcpStream, handler: &mut dyn FnMut(Msg) -> Msg) -> io::Result<()> {
    todo!()
}

/// Sends one request and waits for its reply.
pub fn call(stream: &mut TcpStream, msg: &Msg) -> io::Result<Msg> {
    todo!()
}

/// Runs one operation of `client` over open connections, one to each
/// server it may name: each batch's requests are all written first, then
/// the replies read in the same order (each server answers its
/// connection's requests in order). Every target is taken as online. A
/// connection that fails gives [`Reply::Unavailable`] for what was sent on
/// it; a request to a server with no connection is
/// [`FsError::Unavailable`].
pub fn run(
    client: &mut Client,
    op: Op,
    connections: &mut BTreeMap<Addr, TcpStream>,
) -> Result<Answer, FsError> {
    todo!()
}
