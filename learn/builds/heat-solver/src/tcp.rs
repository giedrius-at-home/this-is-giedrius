//! Milestone 4: the transport over TCP.
//!
//! **A frame.** TCP carries a stream of bytes, not messages, so each
//! message is marked off by a length in front of it, in the format of the
//! lesson *Message passing: ranks, sends, receives*: a header of
//! [`HEADER`] bytes, then the data.
//!
//! ```text
//! u32 length    8 + the data's length: what follows this field
//! u32 source    the sender's rank
//! u32 tag
//! data          length − 8 bytes
//! ```
//!
//! Every number is little-endian. A message of 1 000 `f64` values is a
//! frame of 8 012 bytes whose length field holds 8 008.
//!
//! **A world.** Every rank has a listener, and every pair of ranks one
//! connection, made by [`TcpTransport::join`]: a rank connects to every
//! rank below it, writing its own rank first as a `u32`, and accepts a
//! connection from every rank above it, reading theirs. Every stream has
//! `set_nodelay(true)`, so that a small frame is not held back by Nagle's
//! algorithm.
//!
//! **Reading.** A thread for each stream reads its frames and puts them
//! into one inbox, in the order they arrive, and [`Transport::next`]
//! takes from the inbox. So a sender is never kept waiting by a rank
//! that has not called a receive yet: the reader threads are the repair
//! of the lesson *Deadlock and how to design it out*, where two peers
//! that both write first hang once the kernel's buffers are full.
//!
//! **A forged frame.** A frame whose source is not the rank at the other
//! end of its stream is an error. The reader thread puts
//! `Err(Error::Frame)` into the inbox in that frame's place and reads that
//! stream no further; `next` answers the frames that came before it as
//! usual, and then that error, `Err(Error::Frame)`, which
//! [`Comm::recv`](crate::Comm::recv) hands on to its caller.
//!
//! **Closing.** Dropping a rank's end shuts down every one of its
//! streams, both ways, so that the reader threads at both ends see the
//! stream end and stop. When every stream has ended and the inbox is
//! empty, `next` answers `Err(Error::Closed)`.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::comm::{Error, Message, Result, Transport};

/// The bytes of a frame before its data: length, source and tag.
pub const HEADER: usize = 12;

/// The frame of `message`, header and data.
///
/// # Panics
///
/// When the data is too long for the length field, or the source or the
/// tag does not fit in a `u32`.
pub fn encode_frame(message: &Message) -> Vec<u8> {
    todo!()
}

/// Reads one frame from `reader`.
///
/// `Ok(None)` when the stream ends cleanly before the first byte of a
/// frame. `Err(Error::Frame)` when it ends inside a frame, or when the
/// length field is less than 8; an error of the reader as
/// `Err(Error::Io)`.
pub fn read_frame(reader: &mut impl Read) -> Result<Option<Message>> {
    todo!()
}

/// One rank's end of a world joined by TCP.
pub struct TcpTransport {
    // What it needs: its rank and the world's size, a stream to every
    // other rank, and the inbox the reader threads put their frames into.
    // The fields are yours to choose.
}

impl TcpTransport {
    /// Joins rank `rank` to a world of `addrs.len()` ranks, where rank q
    /// listens at `addrs[q]` and this rank at `listener` (whose address
    /// is `addrs[rank]`). Connects to every lower rank and accepts every
    /// higher one, as the module says, then starts a reader thread for
    /// each stream.
    ///
    /// Every rank must call it at about the same time; a rank connects
    /// to the ones below it whether or not they have reached their
    /// `accept` yet, since the system queues a connection to a listening
    /// socket.
    ///
    /// # Panics
    ///
    /// When `rank` is not less than `addrs.len()`.
    pub fn join(rank: usize, listener: TcpListener, addrs: &[SocketAddr]) -> Result<TcpTransport> {
        todo!()
    }

    /// A world of `size` ranks in this process, each listening on
    /// 127.0.0.1 at a port the system chose, all joined. For tests and
    /// for the study's ranks that are threads.
    pub fn world(size: usize) -> Result<Vec<TcpTransport>> {
        todo!()
    }
}

impl Transport for TcpTransport {
    fn rank(&self) -> usize {
        todo!()
    }

    fn size(&self) -> usize {
        todo!()
    }

    fn deliver(&mut self, dest: usize, message: Message) -> Result<()> {
        todo!()
    }

    fn next(&mut self) -> Result<Message> {
        todo!()
    }
}

impl Drop for TcpTransport {
    fn drop(&mut self) {
        todo!()
    }
}
