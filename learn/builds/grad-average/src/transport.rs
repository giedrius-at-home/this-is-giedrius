//! Given: how ranks talk, with counters, and the format of what they send.
//!
//! A [`Transport`] is one rank's end of a group of `size` ranks: it sends a
//! message of bytes to a named rank and receives the next message from a
//! named rank, as `MPI_Send` and `MPI_Recv` do in *Message passing* (and
//! the lab's `Mesh`). Two are here: [`InMemory`], ranks that are threads
//! of one process joined by channels, and [`Slowed`], any transport made
//! slower by a delay a million bytes, for the measurements. Milestone 4
//! adds yours over TCP.
//!
//! **What a send must not do: wait for the receiver.** A ring all-reduce
//! has every rank send before it receives; if a send waited until the
//! other side read, every rank would wait for ever. `InMemory`'s channels
//! hold any number of messages, so its `send` returns at once.
//!
//! **What is counted.** Every transport keeps [`Counters`]: a call of
//! `send` is one message sent, and its bytes are the payload's length (the
//! bytes passed in, not any framing a transport adds around them); a
//! `recv` that returns is one message received, with its payload's bytes.
//! A message of no bytes is still a message.
//!
//! **What travels.** Vectors of `f32` travel in a [`Wire`] format: 4 bytes
//! a value, or 2 in half precision.

use std::io;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use crate::half::{half, half_bits, half_value};

/// How long a rank waits for a message before it gives up: far longer
/// than any test needs, so that a rank whose partner never sends fails
/// with an error instead of hanging.
pub const LINK_LIMIT: Duration = Duration::from_secs(10);

/// What a rank has sent and received.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counters {
    pub sent_messages: u64,
    pub sent_bytes: u64,
    pub received_messages: u64,
    pub received_bytes: u64,
}

impl Counters {
    /// Counts one message of `bytes` sent.
    pub fn sent(&mut self, bytes: usize) {
        self.sent_messages += 1;
        self.sent_bytes += bytes as u64;
    }

    /// Counts one message of `bytes` received.
    pub fn received(&mut self, bytes: usize) {
        self.received_messages += 1;
        self.received_bytes += bytes as u64;
    }
}

/// One rank's end of a group.
pub trait Transport: Send {
    /// This rank, 0..size.
    fn rank(&self) -> usize;

    /// The ranks in the group.
    fn size(&self) -> usize;

    /// Sends `bytes` to rank `to` without waiting for it to be received.
    /// Messages from one rank to another arrive in the order they were
    /// sent. Sending to itself, or to a rank that does not exist, is an
    /// error of kind `InvalidInput`, and is not counted.
    fn send(&mut self, to: usize, bytes: &[u8]) -> io::Result<()>;

    /// The next message from rank `from`, waiting up to [`LINK_LIMIT`]:
    /// after that an error of kind `TimedOut`. Receiving from itself or a
    /// rank that does not exist is an error of kind `InvalidInput`.
    fn recv(&mut self, from: usize) -> io::Result<Vec<u8>>;

    /// What it has sent and received so far.
    fn counters(&self) -> Counters;
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn rank(&self) -> usize {
        (**self).rank()
    }
    fn size(&self) -> usize {
        (**self).size()
    }
    fn send(&mut self, to: usize, bytes: &[u8]) -> io::Result<()> {
        (**self).send(to, bytes)
    }
    fn recv(&mut self, from: usize) -> io::Result<Vec<u8>> {
        (**self).recv(from)
    }
    fn counters(&self) -> Counters {
        (**self).counters()
    }
}

/// The error for a peer that is this rank or no rank.
pub fn bad_peer(rank: usize, size: usize, peer: usize) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        format!("rank {rank} of {size} cannot talk to rank {peer}"),
    )
}

/// A rank that is a thread of this process, joined to the others by a
/// channel for every ordered pair of ranks.
pub struct InMemory {
    rank: usize,
    size: usize,
    to: Vec<Option<Sender<Vec<u8>>>>,
    from: Vec<Option<Receiver<Vec<u8>>>>,
    counters: Counters,
}

/// `size` ranks joined two by two by channels. Hand each to a thread.
pub fn in_memory(size: usize) -> Vec<InMemory> {
    assert!(size > 0, "a group has at least one rank");
    let mut ranks: Vec<InMemory> = (0..size)
        .map(|rank| InMemory {
            rank,
            size,
            to: (0..size).map(|_| None).collect(),
            from: (0..size).map(|_| None).collect(),
            counters: Counters::default(),
        })
        .collect();
    for a in 0..size {
        for b in 0..size {
            if a != b {
                let (tx, rx) = mpsc::channel();
                ranks[a].to[b] = Some(tx);
                ranks[b].from[a] = Some(rx);
            }
        }
    }
    ranks
}

impl Transport for InMemory {
    fn rank(&self) -> usize {
        self.rank
    }

    fn size(&self) -> usize {
        self.size
    }

    fn send(&mut self, to: usize, bytes: &[u8]) -> io::Result<()> {
        let (rank, size) = (self.rank, self.size);
        let link = self
            .to
            .get(to)
            .and_then(Option::as_ref)
            .ok_or_else(|| bad_peer(rank, size, to))?;
        link.send(bytes.to_vec()).map_err(|_| {
            io::Error::new(io::ErrorKind::BrokenPipe, format!("rank {to} has gone"))
        })?;
        self.counters.sent(bytes.len());
        Ok(())
    }

    fn recv(&mut self, from: usize) -> io::Result<Vec<u8>> {
        let (rank, size) = (self.rank, self.size);
        let link = self
            .from
            .get(from)
            .and_then(Option::as_ref)
            .ok_or_else(|| bad_peer(rank, size, from))?;
        let bytes = match link.recv_timeout(LINK_LIMIT) {
            Ok(bytes) => bytes,
            Err(RecvTimeoutError::Timeout) => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!("rank {rank}: nothing came from rank {from} in {LINK_LIMIT:?}"),
                ));
            }
            Err(RecvTimeoutError::Disconnected) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("rank {rank}: rank {from} has gone"),
                ));
            }
        };
        self.counters.received(bytes.len());
        Ok(bytes)
    }

    fn counters(&self) -> Counters {
        self.counters
    }
}

/// Any transport made slow: before every message it sleeps
/// `delay_per_mb` ms for every million bytes in it. 8 stands for gigabit
/// Ethernet at its line rate, 125 million bytes a second. For the
/// measurements only: no test uses it.
pub struct Slowed<T> {
    pub inner: T,
    pub delay_per_mb: f64,
}

impl<T: Transport> Transport for Slowed<T> {
    fn rank(&self) -> usize {
        self.inner.rank()
    }
    fn size(&self) -> usize {
        self.inner.size()
    }
    fn send(&mut self, to: usize, bytes: &[u8]) -> io::Result<()> {
        if self.delay_per_mb > 0.0 {
            let ms = self.delay_per_mb * bytes.len() as f64 / 1e6;
            thread::sleep(Duration::from_secs_f64(ms / 1e3));
        }
        self.inner.send(to, bytes)
    }
    fn recv(&mut self, from: usize) -> io::Result<Vec<u8>> {
        self.inner.recv(from)
    }
    fn counters(&self) -> Counters {
        self.inner.counters()
    }
}

/// The format of a vector of `f32` on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wire {
    /// 4 bytes a value, little-endian: the value exactly.
    F32,
    /// 2 bytes a value, IEEE binary16 bits, little-endian: the value
    /// rounded to the nearest half, so 65 520 and more are infinite and
    /// less than 2⁻²⁵ is zero.
    Half,
}

impl Wire {
    pub fn bytes_per_value(self) -> usize {
        match self {
            Wire::F32 => 4,
            Wire::Half => 2,
        }
    }

    /// `x` as it arrives: itself, or rounded to the nearest half.
    pub fn round(self, x: f32) -> f32 {
        match self {
            Wire::F32 => x,
            Wire::Half => half(x),
        }
    }

    /// The bytes of `values` in this format (a value that is not exact in
    /// it is rounded).
    pub fn encode(self, values: &[f32]) -> Vec<u8> {
        let mut out = Vec::with_capacity(values.len() * self.bytes_per_value());
        for &v in values {
            match self {
                Wire::F32 => out.extend_from_slice(&v.to_le_bytes()),
                Wire::Half => out.extend_from_slice(&half_bits(v).to_le_bytes()),
            }
        }
        out
    }

    /// The values in `bytes`; an error of kind `InvalidData` when the
    /// length is not a whole number of values.
    pub fn decode(self, bytes: &[u8]) -> io::Result<Vec<f32>> {
        let width = self.bytes_per_value();
        if bytes.len() % width != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} bytes are not values of {width}", bytes.len()),
            ));
        }
        Ok(bytes
            .chunks_exact(width)
            .map(|b| match self {
                Wire::F32 => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                Wire::Half => half_value(u16::from_le_bytes([b[0], b[1]])),
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_carry_and_count() {
        let mut ranks = in_memory(3);
        let mut c = ranks.pop().unwrap();
        let mut b = ranks.pop().unwrap();
        let mut a = ranks.pop().unwrap();
        a.send(2, &[1, 2, 3]).unwrap();
        a.send(2, &[]).unwrap();
        b.send(2, &[9]).unwrap();
        assert_eq!(c.recv(1).unwrap(), [9]);
        assert_eq!(c.recv(0).unwrap(), [1, 2, 3]);
        assert_eq!(c.recv(0).unwrap(), Vec::<u8>::new());
        assert_eq!(a.counters().sent_messages, 2);
        assert_eq!(a.counters().sent_bytes, 3);
        assert_eq!(c.counters().received_messages, 3);
        assert_eq!(c.counters().received_bytes, 4);
        let err = a.send(0, &[1]).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(a.counters().sent_messages, 2);
    }

    #[test]
    fn the_wire_rounds_and_sizes() {
        let v = [1.0, 2049.0, 1e-9, 70_000.0];
        assert_eq!(Wire::F32.decode(&Wire::F32.encode(&v)).unwrap(), v);
        let h = Wire::Half.decode(&Wire::Half.encode(&v)).unwrap();
        assert_eq!(h, [1.0, 2048.0, 0.0, f32::INFINITY]);
        assert_eq!(Wire::Half.encode(&v).len(), 8);
        assert!(Wire::Half.decode(&[1, 2, 3]).is_err());
    }
}
