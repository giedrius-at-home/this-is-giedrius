//! Given: a transport over channels, for ranks that are threads of one
//! process. This module is written for you and is the same in the
//! starter and the reference; the tests stand on it.
//!
//! [`world`] makes the ends of `size` ranks, one for each thread, in one
//! of two modes:
//!
//! - [`Mode::Buffered`]: `deliver` puts the message into the other rank's
//!   inbox and returns at once, however large it is. This is MPI's
//!   **eager** protocol with a buffer that never fills.
//! - [`Mode::Blocking`]: `deliver` returns only once the other rank's
//!   `next` has taken the message. This is the **rendezvous** protocol
//!   (or `MPI_Ssend`) for every message, whatever its size. A program
//!   whose ranks all send before they receive, round a cycle, waits here
//!   for ever, on every run: the deadlock of the lesson *Deadlock and how
//!   to design it out*, made deterministic so that a test can catch it.
//!
//! A rank's end that is dropped closes its inbox: a later `deliver` to it
//! answers `Err(Error::Closed)`, and so does a `deliver` that was waiting
//! for it. When every other rank's end has gone and the inbox is empty,
//! `next` answers `Err(Error::Closed)`.

use std::sync::mpsc::{self, Receiver, Sender, SyncSender};

use crate::comm::{Error, Message, Result, Transport};

/// How [`MemTransport::deliver`] waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Returns at once: an unlimited buffer at the other end.
    Buffered,
    /// Returns once the other rank has taken the message.
    Blocking,
}

/// A message in an inbox, with the way to tell its sender it was taken.
struct Envelope {
    message: Message,
    taken: Option<SyncSender<()>>,
}

/// One rank's end of a world of channels.
pub struct MemTransport {
    rank: usize,
    size: usize,
    mode: Mode,
    inbox: Receiver<Envelope>,
    /// The other ranks' inboxes; `None` at this rank's own place.
    peers: Vec<Option<Sender<Envelope>>>,
}

/// The ends of `size` ranks joined by channels, rank 0 first.
///
/// # Panics
///
/// When `size` is 0.
pub fn world(size: usize, mode: Mode) -> Vec<MemTransport> {
    assert!(size > 0, "a world needs at least one rank");
    let (senders, inboxes): (Vec<_>, Vec<_>) = (0..size).map(|_| mpsc::channel()).unzip();
    inboxes
        .into_iter()
        .enumerate()
        .map(|(rank, inbox)| MemTransport {
            rank,
            size,
            mode,
            inbox,
            peers: senders
                .iter()
                .enumerate()
                .map(|(q, s)| (q != rank).then(|| s.clone()))
                .collect(),
        })
        .collect()
}

impl Transport for MemTransport {
    fn rank(&self) -> usize {
        self.rank
    }

    fn size(&self) -> usize {
        self.size
    }

    fn deliver(&mut self, dest: usize, message: Message) -> Result<()> {
        let Some(Some(peer)) = self.peers.get(dest) else {
            return Err(Error::NoRank {
                rank: dest,
                size: self.size,
            });
        };
        match self.mode {
            Mode::Buffered => peer
                .send(Envelope {
                    message,
                    taken: None,
                })
                .map_err(|_| Error::Closed),
            Mode::Blocking => {
                let (taken, wait) = mpsc::sync_channel(1);
                peer.send(Envelope {
                    message,
                    taken: Some(taken),
                })
                .map_err(|_| Error::Closed)?;
                // Dropped unread when the other end goes: then this fails.
                wait.recv().map_err(|_| Error::Closed)
            }
        }
    }

    fn next(&mut self) -> Result<Message> {
        let envelope = self.inbox.recv().map_err(|_| Error::Closed)?;
        if let Some(taken) = envelope.taken {
            // The sender may have stopped waiting; that is its business.
            let _ = taken.send(());
        }
        Ok(envelope.message)
    }
}
