//! Milestone 8: the real thing, over `std::net::UdpSocket`.
//!
//! The same [`Sender`] and [`Receiver`] as in the simulator, now driven by
//! a loop around a socket and the system clock: `now` is the time since
//! the transfer began. Nothing in the state machines changes; this module
//! is the event loop the simulator was standing in for.
//!
//! An [`Injector`] stands between each end and its socket, because
//! dropping and delaying packets in the kernel (`tc qdisc ... netem`)
//! needs root. Every datagram an end sends is offered to its injector,
//! which drops it with a probability or holds it for a fixed delay; the
//! loop sends what the injector releases.
//!
//! # The loops
//!
//! [`send_file`] writes the whole file into a sender and closes it, then
//! until the sender is done: sends what the sender and the injector give,
//! waits on the socket for at most the time until the sender's timer or
//! the injector's next release (and never more than 50 ms), hands any
//! datagram from the peer to the sender, and fires the timer when its time
//! has come. If no datagram has come from the peer for [`IDLE`], it gives
//! up with `ErrorKind::TimedOut`.
//!
//! The end is the one exception. Once every byte of the file is
//! acknowledged, only the FIN can be outstanding, and the receiver holds
//! the whole file; if the ACK of the FIN never comes, because the receiver
//! has finished and gone, `send_file` returns `Ok` all the same: when the
//! timer has expired [`FIN_TRIES`] times since the last byte was
//! acknowledged (the FIN sent once and resent that many times), or when
//! [`IDLE`] passes with no answer. (TCP's FIN-WAIT states and TIME-WAIT
//! handle this end properly; this transport has neither.)
//!
//! [`recv_file`] waits for the first datagram, takes its source as the
//! peer, and then hands every datagram from that peer to a receiver, reads
//! what the receiver delivers, and sends its ACKs through the injector.
//! When the stream has ended it stays until nothing has come from the
//! peer for [`LINGER`], answering any datagram that comes (the sender may
//! not have had its last ACK, and resends its FIN), and returns the bytes.
//! After the first datagram, if nothing comes for [`IDLE`] before the
//! stream has ended, it gives up with `ErrorKind::TimedOut`.

use std::collections::VecDeque;
use std::io;
use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crate::config::Config;
use crate::receiver::{Receiver, ReceiverStats};
use crate::rng::Rng;
use crate::sender::{Sender, SenderStats};
use crate::time::Time;

/// How long an end waits for its peer before it gives up.
pub const IDLE: Duration = Duration::from_secs(10);
/// How long a receiver stays after the end of the stream, counted from
/// the last datagram from the peer.
pub const LINGER: Duration = Duration::from_secs(1);
/// How many expiries of the timer, once every byte is acknowledged, before
/// a sender stops waiting for the ACK of its FIN.
pub const FIN_TRIES: u64 = 4;

/// Drops and delays datagrams in user space, in place of `netem`.
pub struct Injector {
    // Your fields. It needs to hold the loss rate, the delay, a seeded
    // `Rng`, the datagrams held with the time each is due, and the counts.
}

impl Injector {
    /// Drops each datagram with probability `loss` (from a generator
    /// seeded with `seed`) and holds the others for `delay`.
    pub fn new(loss: f64, delay: Duration, seed: u64) -> Injector {
        todo!()
    }

    /// An injector that passes everything at once.
    pub fn none() -> Injector {
        todo!()
    }

    /// Offers a datagram at `now`: one draw of the generator decides
    /// whether it is dropped, and if not it is due at `now + delay`.
    pub fn offer(&mut self, now: Time, datagram: Vec<u8>) {
        todo!()
    }

    /// When the next held datagram is due.
    pub fn next_due(&self) -> Option<Time> {
        todo!()
    }

    /// The next held datagram that is due at `now`, oldest first.
    pub fn pop_due(&mut self, now: Time) -> Option<Vec<u8>> {
        todo!()
    }

    /// Datagrams dropped so far.
    pub fn dropped(&self) -> u64 {
        todo!()
    }

    /// Datagrams passed (held or released) so far.
    pub fn passed(&self) -> u64 {
        todo!()
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        todo!()
    }
}

/// What one end of a transfer did.
#[derive(Clone, Debug, Default)]
pub struct TransferReport {
    /// Bytes of the file moved.
    pub bytes: u64,
    /// From the start of the loop to its end (for the receiver, to the end
    /// of the stream, without the linger).
    pub elapsed: Duration,
    /// Datagrams written to the socket.
    pub datagrams_sent: u64,
    /// Datagrams the injector dropped.
    pub injected_drops: u64,
    pub sender: Option<SenderStats>,
    pub receiver: Option<ReceiverStats>,
}

impl TransferReport {
    /// Bits a second.
    pub fn goodput_bps(&self) -> f64 {
        todo!()
    }
}

/// Sends `data` to `peer` from `socket` and returns when every byte and
/// the FIN are acknowledged.
pub fn send_file(
    socket: &UdpSocket,
    peer: SocketAddr,
    data: &[u8],
    config: &Config,
    injector: &mut Injector,
) -> io::Result<TransferReport> {
    todo!()
}

/// Receives one stream on `socket`, from whoever sends first, and returns
/// its bytes.
pub fn recv_file(
    socket: &UdpSocket,
    config: &Config,
    injector: &mut Injector,
) -> io::Result<(Vec<u8>, TransferReport)> {
    todo!()
}
