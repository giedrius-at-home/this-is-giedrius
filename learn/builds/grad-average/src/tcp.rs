//! Milestone 4: a transport over TCP on 127.0.0.1.
//!
//! The same [`Transport`] as the channels, between threads that could as
//! well be processes on two machines: what `torch.distributed` with the
//! Gloo backend does between your laptops, without the rendezvous.
//!
//! **The mesh.** [`tcp_mesh`] makes `size` ranks in this process: each
//! listens on 127.0.0.1 on a port the system chooses (port 0), and every
//! pair of ranks gets one connection, which carries messages both ways.
//! No listener is left open after the mesh is made. Set `TCP_NODELAY` on
//! every connection: an all-reduce sends small messages and waits for the
//! answer, which is what Nagle's algorithm makes slow.
//!
//! **Framing.** A message is its payload's length as 4 bytes, little-endian
//! (`u32`), then the payload. The 4 bytes are not counted in
//! [`Counters`]: the counters see the payload only, the same as for the
//! channels, so the two transports count the same.
//!
//! **A send does not wait.** A ring in which every rank sends before it
//! receives must not deadlock however large the message, and a socket's
//! buffer holds only so much: once it is full, a write waits until the
//! other side reads, and the other side is writing too. So `send` hands
//! the framed message to a writer thread of its link (one a link), which
//! writes in order, and returns at once. A write that fails ends that
//! link's writer; the next `send` on that link is an error.
//!
//! **Nothing hangs.** Every read gives up after the mesh's limit,
//! `LINK_LIMIT` for [`tcp_mesh`], with an error of kind `TimedOut` (a read
//! timeout on the socket), and every write likewise (a write timeout).
//! On Linux and macOS a read timeout comes back as an error of kind
//! `WouldBlock` (the documentation of `TcpStream::set_read_timeout` says
//! Unix typically does): return it as `TimedOut`. Sending to itself or to
//! no rank is `InvalidInput`. When a `Tcp` is dropped its writers finish
//! what they were given and end.
//!
//! **What is new here** beside the lab's `Mesh`: a writer thread a link,
//! so that a send never waits; the counters, payload only; the framing of
//! bytes; and the timeouts. The tests check the options on every link
//! ([`Tcp::stream`]) and a read that times out ([`tcp_mesh_with_limit`]
//! with a short limit), because a mesh without them passes every other
//! test: it hangs only when a partner stays connected and sends nothing.

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use crate::transport::{Counters, LINK_LIMIT, Transport, bad_peer};

/// One rank's end of a mesh of TCP connections. Its fields are yours to
/// choose: it must know its rank and the group's size, hold for every
/// other rank a stream to read from and a way to hand frames to that
/// link's writer thread, and keep its counters.
pub struct Tcp {}

/// `size` ranks joined two by two by TCP on 127.0.0.1. Hand each to a
/// thread. Every link has `TCP_NODELAY` and a read and a write timeout of
/// `LINK_LIMIT`: `tcp_mesh_with_limit(size, LINK_LIMIT)`.
pub fn tcp_mesh(size: usize) -> io::Result<Vec<Tcp>> {
    todo!()
}

/// The same mesh with read and write timeouts of `limit` on every link,
/// so that a test can see a read time out without waiting 10 s.
pub fn tcp_mesh_with_limit(size: usize, limit: Duration) -> io::Result<Vec<Tcp>> {
    todo!()
}

impl Tcp {
    /// The stream of the link to `peer`, to read its options: `None` for
    /// this rank itself or a rank that does not exist. (The writer
    /// thread's clone of it shares the socket, so its options too.)
    pub fn stream(&self, peer: usize) -> Option<&TcpStream> {
        todo!()
    }
}

impl Transport for Tcp {
    fn rank(&self) -> usize {
        todo!()
    }

    fn size(&self) -> usize {
        todo!()
    }

    fn send(&mut self, to: usize, bytes: &[u8]) -> io::Result<()> {
        todo!()
    }

    fn recv(&mut self, from: usize) -> io::Result<Vec<u8>> {
        todo!()
    }

    fn counters(&self) -> Counters {
        todo!()
    }
}
