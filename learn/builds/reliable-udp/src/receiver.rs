//! Milestones 2, 3 and 5: the receiver, a state machine.
//!
//! The receiver takes datagrams ([`Receiver::on_datagram`]), gives the
//! application the stream in order ([`Receiver::read`]), and gives ACKs to
//! send ([`Receiver::poll_transmit`]). Like the sender, it reads no clock
//! and no socket.
//!
//! # What it accepts
//!
//! RCV.NXT is the next sequence number it expects, starting at the
//! `Config`'s `isn`. Its window is the receive buffer less the bytes it
//! holds in order that the application has not read; the right edge of
//! the window is RCV.NXT plus the window. Of the payload of a datagram it
//! keeps only the bytes from RCV.NXT up to the right edge; bytes outside
//! that are dropped (and a whole datagram outside it is a duplicate or
//! beyond the window). A FIN is taken when all the payload before it is
//! inside the window; the FIN's sequence number is the one after its
//! payload.
//!
//! Bytes that start at RCV.NXT are delivered: RCV.NXT moves past them,
//! and past any bytes held out of order that now follow on. When RCV.NXT
//! reaches the FIN, it moves past the FIN too, and the stream has ended.
//! With SACK on, bytes inside the window but after RCV.NXT are held out
//! of order; without it, they are dropped (go-back-N).
//!
//! # What it answers
//!
//! Every datagram that carries payload or a FIN (and decodes, with the
//! right connection id) is answered at once with one ACK (RFC 2018
//! section 4: "an ACK for every valid segment that arrives containing new
//! data", and duplicates too): the ACK flag, the acknowledgement number
//! RCV.NXT, the window, sequence number 0, no payload. A zero window is
//! answered like any other (RFC 9293 section 3.8.6.1: an ACK "showing
//! its next expected sequence number and current window (zero)").
//!
//! With SACK on, an ACK lists up to three blocks of the bytes held out of
//! order. First, as RFC 2018 section 4 says it MUST, the block that holds
//! the segment that triggered the ACK, unless that segment moved RCV.NXT.
//! Then the blocks that recent ACKs reported first, newest first, each
//! once (a block that has grown since is reported as it is now); then any
//! other blocks held, lowest first. RFC 2018 asks only that the most
//! recently reported blocks be repeated, and says the blocks after the
//! first "may be listed in arbitrary order": this order is the build's
//! choice, and milestone 3 tests it. A block whose last byte is the one before
//! a FIN the receiver has taken covers the FIN's sequence number too, so
//! that the sender can see the FIN arrived. The receiver never discards
//! what it has reported (it does not renege).
//!
//! Every ACK advertises the window as it is, the buffer less what is
//! unread. That is a simplification of RFC 9293 section 3.8.6.2.2, the
//! receiver's silly window avoidance, which keeps the right edge
//! RCV.NXT + RCV.WND fixed until the space not yet advertised reaches
//! min(RCV.BUFF / 2, MSS), and so never moves the edge by less.
//!
//! The same amount, the smaller of half the buffer and one MSS, is used
//! here only as the threshold for an unsolicited **window update**: after
//! the application reads, the receiver sends one (an ACK like the others,
//! with no first block of its own) when the window last advertised was
//! smaller than the threshold and the window is now larger than it by at
//! least the threshold. A window that was advertised at least that large
//! needs no update: the sender can still send, and the ACKs of what it
//! sends carry the new window.

use std::collections::{BTreeMap, VecDeque};

use crate::config::Config;
use crate::time::Time;
use crate::wire::{MAX_SACK_BLOCKS, Packet, SackBlock};

/// What a receiver did, counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReceiverStats {
    /// Datagrams with payload or a FIN.
    pub segments: u64,
    /// Of those, the ones that brought no byte it did not have (duplicates,
    /// or nothing inside the window).
    pub duplicates: u64,
    /// Of those, the ones whose new bytes did not start at RCV.NXT.
    pub out_of_order: u64,
    /// Datagrams that did not decode.
    pub malformed: u64,
    /// ACKs sent, window updates included.
    pub acks: u64,
    /// Window updates sent.
    pub window_updates: u64,
}

/// The receiving half of a connection.
pub struct Receiver {
    // Your fields. It needs to hold the configuration, RCV.NXT, the bytes
    // delivered and not yet read, the blocks held out of order, where the
    // FIN is, the blocks recently reported first, the ACKs waiting to be
    // sent, the window last advertised, and the counts.
}

impl Receiver {
    pub fn new(config: &Config) -> Receiver {
        todo!()
    }

    /// The window it would advertise now, in bytes.
    pub fn window(&self) -> u32 {
        todo!()
    }

    /// RCV.NXT, as a sequence number.
    pub fn rcv_nxt(&self) -> u32 {
        todo!()
    }

    /// Bytes in order that the application has not read.
    pub fn readable(&self) -> usize {
        todo!()
    }

    /// Whether the FIN has arrived in order and every byte before it has
    /// been read.
    pub fn is_finished(&self) -> bool {
        todo!()
    }

    /// The blocks held out of order, lowest first, as SACK blocks.
    pub fn held_blocks(&self) -> Vec<SackBlock> {
        todo!()
    }

    pub fn stats(&self) -> ReceiverStats {
        todo!()
    }

    /// Handles one datagram from the sender.
    pub fn on_datagram(&mut self, datagram: &[u8], _now: Time) {
        todo!()
    }

    /// Gives the application up to `buf.len()` bytes of the stream, in
    /// order; the number given.
    pub fn read(&mut self, buf: &mut [u8]) -> usize {
        todo!()
    }

    /// The next ACK to send, if any. Call it until it gives `None`.
    pub fn poll_transmit(&mut self, _now: Time) -> Option<Vec<u8>> {
        todo!()
    }
}
