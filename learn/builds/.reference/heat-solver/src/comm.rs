//! Milestone 4: the message layer.
//!
//! A **rank** is a number from 0 to P − 1 and a part of the program that
//! shares no memory with the others. It talks to them only through its
//! [`Comm`]: [`Comm::send`] a message with a **tag** to a destination,
//! [`Comm::recv`] the first message that matches a **source** and a tag,
//! either of which may be a wildcard (`None`).
//!
//! Underneath is a [`Transport`], which only moves messages: it delivers
//! one to a rank, and hands a rank the messages that arrived for it in
//! the order they arrived. Two are in the crate: channels in one process
//! ([`crate::mem`], given) and TCP ([`crate::tcp`], yours).
//!
//! **Matching.** A receive takes the earliest message that fits. Messages
//! that arrive while a rank waits for another one are kept, in the order
//! they came, in a queue of **unexpected** messages, and every receive
//! looks there first. That keeps MPI's **non-overtaking** rule: of two
//! messages from one sender that both fit a receive, it takes the one
//! sent first. (A transport delivers each sender's messages in the order
//! they were sent; the queue must not change that order.) Between two
//! senders there is no order to keep: whichever arrived first.
//!
//! **To itself.** A rank may send to itself: the message goes straight
//! into its own queue, past the transport, and a later receive takes it.
//!
//! **Values.** The payload is bytes. A row of temperatures travels as
//! [`to_bytes`] makes it, eight little-endian bytes a value: the 64 bits
//! of every `f64` cross unchanged, so a halo row is the very value its
//! owner holds.

use std::collections::VecDeque;
use std::fmt;
use std::io;

/// One message: who sent it, its tag, and its bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub source: usize,
    pub tag: u32,
    pub data: Vec<u8>,
}

/// What can go wrong between ranks.
#[derive(Debug)]
pub enum Error {
    /// A rank that is not one of the `size` ranks was named.
    NoRank { rank: usize, size: usize },
    /// The other side has gone: no message can be delivered, or none can
    /// come any more.
    Closed,
    /// The bytes on a stream are not a frame.
    Frame(String),
    /// The system said no.
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::NoRank { rank, size } => write!(f, "there is no rank {rank} among {size}"),
            Error::Closed => write!(f, "the other side has gone"),
            Error::Frame(why) => write!(f, "not a frame: {why}"),
            Error::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Error {
        Error::Io(e)
    }
}

/// The crate's result.
pub type Result<T> = std::result::Result<T, Error>;

/// What moves messages between ranks. One value of it is one rank's end.
pub trait Transport: Send {
    /// This rank.
    fn rank(&self) -> usize;

    /// How many ranks there are.
    fn size(&self) -> usize;

    /// Delivers `message` to rank `dest`, another rank than this one.
    /// When it returns depends on the transport: at once, once the bytes
    /// are written, or once the other side has taken the message.
    fn deliver(&mut self, dest: usize, message: Message) -> Result<()>;

    /// The next message that arrived for this rank, waiting until one
    /// does. One sender's messages come in the order it sent them.
    /// `Err(Error::Closed)` when none can come any more.
    fn next(&mut self) -> Result<Message>;
}

/// A rank's end of the world: a transport and the queue of unexpected
/// messages.
pub struct Comm<T: Transport> {
    transport: T,
    unexpected: VecDeque<Message>,
}

impl<T: Transport> Comm<T> {
    /// A rank's end over `transport`, with nothing queued.
    pub fn new(transport: T) -> Comm<T> {
        Comm {
            transport,
            unexpected: VecDeque::new(),
        }
    }

    /// This rank.
    pub fn rank(&self) -> usize {
        self.transport.rank()
    }

    /// How many ranks there are.
    pub fn size(&self) -> usize {
        self.transport.size()
    }

    /// Sends a copy of `data` to rank `dest` with `tag`, this rank as its
    /// source. To this rank itself it goes into the queue; to any other,
    /// through the transport, and it returns when the transport's
    /// `deliver` does.
    ///
    /// `Err(Error::NoRank)` when `dest` is not a rank.
    pub fn send(&mut self, dest: usize, tag: u32, data: &[u8]) -> Result<()> {
        let size = self.size();
        if dest >= size {
            return Err(Error::NoRank { rank: dest, size });
        }
        let message = Message {
            source: self.rank(),
            tag,
            data: data.to_vec(),
        };
        if dest == self.rank() {
            self.unexpected.push_back(message);
            Ok(())
        } else {
            self.transport.deliver(dest, message)
        }
    }

    /// The earliest message that matches `source` and `tag` (`None`
    /// matches any): first from the queue of unexpected messages, in the
    /// order they arrived, then from the transport, queueing every
    /// message that does not match, until one does.
    ///
    /// `Err(Error::NoRank)` when `source` names no rank; the transport's
    /// error when it has one.
    pub fn recv(&mut self, source: Option<usize>, tag: Option<u32>) -> Result<Message> {
        let size = self.size();
        if let Some(rank) = source.filter(|&s| s >= size) {
            return Err(Error::NoRank { rank, size });
        }
        let fits =
            |m: &Message| source.is_none_or(|s| s == m.source) && tag.is_none_or(|t| t == m.tag);
        if let Some(at) = self.unexpected.iter().position(fits) {
            return Ok(self.unexpected.remove(at).expect("a position just found"));
        }
        loop {
            let message = self.transport.next()?;
            if fits(&message) {
                return Ok(message);
            }
            self.unexpected.push_back(message);
        }
    }

    /// How many messages wait in the queue of unexpected messages.
    pub fn pending(&self) -> usize {
        self.unexpected.len()
    }

    /// The transport, to look at.
    pub fn transport(&self) -> &T {
        &self.transport
    }
}

/// The values as bytes: eight little-endian bytes a value, in order.
pub fn to_bytes(values: &[f64]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// The values of bytes made by [`to_bytes`], to the bit.
///
/// `Err(Error::Frame)` when the length is not a multiple of 8.
pub fn from_bytes(bytes: &[u8]) -> Result<Vec<f64>> {
    if !bytes.len().is_multiple_of(8) {
        return Err(Error::Frame(format!(
            "{} bytes are not a whole number of f64",
            bytes.len()
        )));
    }
    let (values, _) = bytes.as_chunks::<8>();
    Ok(values.iter().map(|b| f64::from_le_bytes(*b)).collect())
}
