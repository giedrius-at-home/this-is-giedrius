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

/// One link: the stream to read from and the queue of the writer thread.
struct Link {
    reader: TcpStream,
    writer: Sender<Vec<u8>>,
}

/// One rank's end of a mesh of TCP connections. Its fields are yours to
/// choose: it must know its rank and the group's size, hold for every
/// other rank a stream to read from and a way to hand frames to that
/// link's writer thread, and keep its counters.
pub struct Tcp {
    rank: usize,
    size: usize,
    links: Vec<Option<Link>>,
    counters: Counters,
}

/// `size` ranks joined two by two by TCP on 127.0.0.1. Hand each to a
/// thread. Every link has `TCP_NODELAY` and a read and a write timeout of
/// `LINK_LIMIT`: `tcp_mesh_with_limit(size, LINK_LIMIT)`.
pub fn tcp_mesh(size: usize) -> io::Result<Vec<Tcp>> {
    tcp_mesh_with_limit(size, LINK_LIMIT)
}

/// The same mesh with read and write timeouts of `limit` on every link,
/// so that a test can see a read time out without waiting 10 s.
pub fn tcp_mesh_with_limit(size: usize, limit: Duration) -> io::Result<Vec<Tcp>> {
    assert!(size > 0, "a group has at least one rank");
    let listeners = (0..size)
        .map(|_| TcpListener::bind(("127.0.0.1", 0)))
        .collect::<io::Result<Vec<_>>>()?;
    let mut streams: Vec<Vec<Option<TcpStream>>> = (0..size)
        .map(|_| (0..size).map(|_| None).collect())
        .collect();
    let pairs = (0..size).flat_map(|i| (i + 1..size).map(move |j| (i, j)));
    for (i, j) in pairs {
        let a = TcpStream::connect(listeners[j].local_addr()?)?;
        let (b, _) = listeners[j].accept()?;
        for s in [&a, &b] {
            s.set_nodelay(true)?;
            s.set_read_timeout(Some(limit))?;
            s.set_write_timeout(Some(limit))?;
        }
        streams[i][j] = Some(a);
        streams[j][i] = Some(b);
    }
    drop(listeners);
    streams
        .into_iter()
        .enumerate()
        .map(|(rank, row)| {
            let links = row
                .into_iter()
                .map(|s| s.map(link).transpose())
                .collect::<io::Result<Vec<_>>>()?;
            Ok(Tcp {
                rank,
                size,
                links,
                counters: Counters::default(),
            })
        })
        .collect()
}

/// A link over `stream`, with its writer thread.
fn link(stream: TcpStream) -> io::Result<Link> {
    let mut out = stream.try_clone()?;
    let (writer, queue) = mpsc::channel::<Vec<u8>>();
    thread::spawn(move || {
        for frame in queue {
            if out.write_all(&frame).is_err() {
                break; // the link is broken: the next send says so
            }
        }
    });
    Ok(Link {
        reader: stream,
        writer,
    })
}

impl Tcp {
    /// The stream of the link to `peer`, to read its options: `None` for
    /// this rank itself or a rank that does not exist. (The writer
    /// thread's clone of it shares the socket, so its options too.)
    pub fn stream(&self, peer: usize) -> Option<&TcpStream> {
        self.links.get(peer)?.as_ref().map(|l| &l.reader)
    }

    fn link(&mut self, peer: usize) -> io::Result<&mut Link> {
        let (rank, size) = (self.rank, self.size);
        self.links
            .get_mut(peer)
            .and_then(Option::as_mut)
            .ok_or_else(|| bad_peer(rank, size, peer))
    }
}

impl Transport for Tcp {
    fn rank(&self) -> usize {
        self.rank
    }

    fn size(&self) -> usize {
        self.size
    }

    fn send(&mut self, to: usize, bytes: &[u8]) -> io::Result<()> {
        let length = u32::try_from(bytes.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "a message over 4 GiB"))?;
        let mut frame = Vec::with_capacity(4 + bytes.len());
        frame.extend_from_slice(&length.to_le_bytes());
        frame.extend_from_slice(bytes);
        self.link(to)?.writer.send(frame).map_err(|_| {
            io::Error::new(
                io::ErrorKind::BrokenPipe,
                format!("the link to rank {to} is broken"),
            )
        })?;
        self.counters.sent(bytes.len());
        Ok(())
    }

    fn recv(&mut self, from: usize) -> io::Result<Vec<u8>> {
        let reader = &mut self.link(from)?.reader;
        let mut head = [0; 4];
        reader.read_exact(&mut head).map_err(timed_out)?;
        let mut payload = vec![0; u32::from_le_bytes(head) as usize];
        reader.read_exact(&mut payload).map_err(timed_out)?;
        self.counters.received(payload.len());
        Ok(payload)
    }

    fn counters(&self) -> Counters {
        self.counters
    }
}

/// A read timeout shows as `WouldBlock` on some systems and `TimedOut` on
/// others: always `TimedOut` here.
fn timed_out(e: io::Error) -> io::Error {
    if e.kind() == io::ErrorKind::WouldBlock {
        io::Error::new(io::ErrorKind::TimedOut, "nothing came in time")
    } else {
        e
    }
}
