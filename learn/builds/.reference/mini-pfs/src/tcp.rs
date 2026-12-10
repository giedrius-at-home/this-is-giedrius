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
    let mut header = [0u8; HEADER_LEN];
    let mut got = 0;
    while got < HEADER_LEN {
        let n = stream.read(&mut header[got..])?;
        if n == 0 {
            return if got == 0 {
                Ok(None)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        got += n;
    }
    let len = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
    if len > MAX_BODY {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a frame over 64 MiB",
        ));
    }
    let mut frame = header.to_vec();
    frame.resize(HEADER_LEN + len as usize, 0);
    stream.read_exact(&mut frame[HEADER_LEN..])?;
    Ok(Some(frame))
}

fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

/// Serves one connection: each request through `handler`, each reply
/// written back, until the client closes it.
pub fn serve(mut stream: TcpStream, handler: &mut dyn FnMut(Msg) -> Msg) -> io::Result<()> {
    while let Some(frame) = read_frame(&mut stream)? {
        let msg = decode(&frame).map_err(invalid)?;
        stream.write_all(&encode(&handler(msg)))?;
    }
    Ok(())
}

/// Sends one request and waits for its reply.
pub fn call(stream: &mut TcpStream, msg: &Msg) -> io::Result<Msg> {
    stream.write_all(&encode(msg))?;
    let frame = read_frame(stream)?.ok_or_else(|| io::Error::from(io::ErrorKind::UnexpectedEof))?;
    decode(&frame).map_err(invalid)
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
    let targets = vec![TargetState::Online; usize::from(u16::MAX) + 1];
    let mut step = client.start(op, &targets);
    loop {
        let requests = match step {
            Step::Done(result) => return result,
            Step::Send(requests) => requests,
        };
        let mut sent = Vec::new();
        for request in &requests {
            let stream = connections
                .get_mut(&request.to)
                .ok_or(FsError::Unavailable)?;
            sent.push(stream.write_all(&encode(&request.msg)).is_ok());
        }
        let mut replies = Vec::new();
        for (request, ok) in requests.iter().zip(sent) {
            let stream = connections
                .get_mut(&request.to)
                .ok_or(FsError::Unavailable)?;
            let reply = if ok {
                match read_frame(stream) {
                    Ok(Some(frame)) => decode(&frame).map_or(Reply::Unavailable, Reply::Msg),
                    _ => Reply::Unavailable,
                }
            } else {
                Reply::Unavailable
            };
            replies.push(reply);
        }
        step = client.resume(replies, &targets);
    }
}
