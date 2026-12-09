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
    let length = u32::try_from(8 + message.data.len()).expect("a message of under 4 GiB");
    let source = u32::try_from(message.source).expect("a rank that fits in a u32");
    let mut frame = Vec::with_capacity(HEADER + message.data.len());
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(&source.to_le_bytes());
    frame.extend_from_slice(&message.tag.to_le_bytes());
    frame.extend_from_slice(&message.data);
    frame
}

/// Reads one frame from `reader`.
///
/// `Ok(None)` when the stream ends cleanly before the first byte of a
/// frame. `Err(Error::Frame)` when it ends inside a frame, or when the
/// length field is less than 8; an error of the reader as
/// `Err(Error::Io)`.
pub fn read_frame(reader: &mut impl Read) -> Result<Option<Message>> {
    let mut length = [0; 4];
    let mut got = 0;
    while got < 4 {
        match reader.read(&mut length[got..]) {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => return Err(Error::Frame("the stream ends inside a length".into())),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(Error::Io(e)),
        }
    }
    let length = u32::from_le_bytes(length) as usize;
    if length < 8 {
        return Err(Error::Frame(format!(
            "a length of {length}, less than its source and tag"
        )));
    }
    let mut rest = vec![0; length];
    reader.read_exact(&mut rest).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Error::Frame(format!("the stream ends inside a frame of {length} bytes"))
        } else {
            Error::Io(e)
        }
    })?;
    let word = |at: usize| u32::from_le_bytes(rest[at..at + 4].try_into().expect("four bytes"));
    Ok(Some(Message {
        source: word(0) as usize,
        tag: word(4),
        data: rest[8..].to_vec(),
    }))
}

/// One rank's end of a world joined by TCP.
pub struct TcpTransport {
    rank: usize,
    size: usize,
    /// The stream to every other rank; `None` at this rank's own place.
    streams: Vec<Option<TcpStream>>,
    /// What the reader threads read, in the order it arrived.
    inbox: Receiver<Result<Message>>,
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
        let size = addrs.len();
        assert!(rank < size, "rank {rank} of a world of {size}");
        let mut streams: Vec<Option<TcpStream>> = (0..size).map(|_| None).collect();
        for (q, addr) in addrs.iter().enumerate().take(rank) {
            let mut stream = TcpStream::connect(addr)?;
            stream.write_all(&(rank as u32).to_le_bytes())?;
            streams[q] = Some(stream);
        }
        for _ in rank + 1..size {
            let (mut stream, _) = listener.accept()?;
            let mut who = [0; 4];
            stream.read_exact(&mut who)?;
            let q = u32::from_le_bytes(who) as usize;
            if q <= rank || q >= size || streams[q].is_some() {
                return Err(Error::Frame(format!(
                    "rank {rank} was joined by rank {q}, which it did not expect"
                )));
            }
            streams[q] = Some(stream);
        }
        let (sender, inbox) = mpsc::channel();
        for (q, stream) in streams.iter().enumerate() {
            if let Some(stream) = stream {
                stream.set_nodelay(true)?;
                let reader = stream.try_clone()?;
                let sender = sender.clone();
                thread::spawn(move || read_stream(reader, q, sender));
            }
        }
        Ok(TcpTransport {
            rank,
            size,
            streams,
            inbox,
        })
    }

    /// A world of `size` ranks in this process, each listening on
    /// 127.0.0.1 at a port the system chose, all joined. For tests and
    /// for the study's ranks that are threads.
    pub fn world(size: usize) -> Result<Vec<TcpTransport>> {
        let listeners = (0..size)
            .map(|_| TcpListener::bind("127.0.0.1:0"))
            .collect::<io::Result<Vec<_>>>()?;
        let addrs = listeners
            .iter()
            .map(TcpListener::local_addr)
            .collect::<io::Result<Vec<_>>>()?;
        let addrs = &addrs;
        thread::scope(|s| {
            let joining: Vec<_> = listeners
                .into_iter()
                .enumerate()
                .map(|(rank, listener)| s.spawn(move || TcpTransport::join(rank, listener, addrs)))
                .collect();
            joining
                .into_iter()
                .map(|h| h.join().expect("a joining thread panicked"))
                .collect()
        })
    }
}

/// A reader thread: frames from rank `q`'s stream into the inbox, until
/// the stream ends or the inbox has gone.
fn read_stream(mut stream: TcpStream, q: usize, inbox: Sender<Result<Message>>) {
    loop {
        let item = match read_frame(&mut stream) {
            Ok(None) => return,
            Ok(Some(m)) if m.source != q => Err(Error::Frame(format!(
                "a frame from rank {} on the stream of rank {q}",
                m.source
            ))),
            other => other.map(|m| m.expect("not None")),
        };
        let failed = item.is_err();
        if inbox.send(item).is_err() || failed {
            return;
        }
    }
}

impl Transport for TcpTransport {
    fn rank(&self) -> usize {
        self.rank
    }

    fn size(&self) -> usize {
        self.size
    }

    fn deliver(&mut self, dest: usize, message: Message) -> Result<()> {
        let size = self.size;
        let stream = self
            .streams
            .get_mut(dest)
            .and_then(Option::as_mut)
            .ok_or(Error::NoRank { rank: dest, size })?;
        stream.write_all(&encode_frame(&message))?;
        Ok(())
    }

    fn next(&mut self) -> Result<Message> {
        self.inbox.recv().map_err(|_| Error::Closed)?
    }
}

impl Drop for TcpTransport {
    fn drop(&mut self) {
        for stream in self.streams.iter().flatten() {
            // Already shut by the other end, perhaps: nothing to do then.
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}
