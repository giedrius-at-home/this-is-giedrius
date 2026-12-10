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
    config: Config,
    rcv_nxt: u64,
    unread: VecDeque<u8>,
    /// Blocks held out of order, by first offset: disjoint and never
    /// touching.
    held: BTreeMap<u64, Vec<u8>>,
    fin_at: Option<u64>,
    ended: bool,
    /// An offset inside each block recent ACKs reported first, newest
    /// first.
    recent: Vec<u64>,
    outbox: VecDeque<Vec<u8>>,
    advertised: u64,
    stats: ReceiverStats,
}

impl Receiver {
    pub fn new(config: &Config) -> Receiver {
        Receiver {
            config: config.clone(),
            rcv_nxt: 0,
            unread: VecDeque::new(),
            held: BTreeMap::new(),
            fin_at: None,
            ended: false,
            recent: Vec::new(),
            outbox: VecDeque::new(),
            advertised: config.recv_buffer as u64,
            stats: ReceiverStats::default(),
        }
    }

    /// The window it would advertise now, in bytes.
    pub fn window(&self) -> u32 {
        u32::try_from(self.config.recv_buffer.saturating_sub(self.unread.len())).unwrap_or(u32::MAX)
    }

    /// RCV.NXT, as a sequence number.
    pub fn rcv_nxt(&self) -> u32 {
        self.seq(self.rcv_nxt)
    }

    /// Bytes in order that the application has not read.
    pub fn readable(&self) -> usize {
        self.unread.len()
    }

    /// Whether the FIN has arrived in order and every byte before it has
    /// been read.
    pub fn is_finished(&self) -> bool {
        self.ended && self.unread.is_empty()
    }

    /// The blocks held out of order, lowest first, as SACK blocks.
    pub fn held_blocks(&self) -> Vec<SackBlock> {
        self.held
            .iter()
            .map(|(&start, bytes)| self.block(start, bytes.len()))
            .collect()
    }

    pub fn stats(&self) -> ReceiverStats {
        self.stats
    }

    /// Handles one datagram from the sender.
    pub fn on_datagram(&mut self, datagram: &[u8], _now: Time) {
        let packet = match Packet::decode(datagram) {
            Ok(p) => p,
            Err(_) => {
                self.stats.malformed += 1;
                return;
            }
        };
        if packet.conn != self.config.conn || (packet.payload.is_empty() && !packet.fin) {
            return;
        }
        self.stats.segments += 1;
        let start = i64::from(packet.seq.wrapping_sub(self.seq(self.rcv_nxt)) as i32)
            + i64::try_from(self.rcv_nxt).unwrap_or(i64::MAX);
        let len = packet.payload.len() as i64;
        let end = start + len;
        let edge = i64::try_from(self.rcv_nxt + u64::from(self.window())).unwrap_or(i64::MAX);
        let nxt = i64::try_from(self.rcv_nxt).unwrap_or(i64::MAX);

        if packet.fin && end <= edge && end >= nxt && !self.ended {
            self.fin_at = Some(end.unsigned_abs());
        }
        let from = start.max(nxt);
        let to = end.min(edge);
        let mut trigger = None;
        let mut new_bytes = false;
        if from < to {
            let bytes = &packet.payload[(from - start) as usize..(to - start) as usize];
            let from = from.unsigned_abs();
            if from == self.rcv_nxt {
                new_bytes = true;
                self.unread.extend(bytes);
                self.rcv_nxt += bytes.len() as u64;
                self.pull_held();
            } else {
                new_bytes = self.hold(from, bytes) || new_bytes;
                self.stats.out_of_order += 1;
                if self.config.sack {
                    trigger = Some(from);
                }
            }
        } else if self.config.sack && start >= nxt {
            // A duplicate of something held: its block is still first.
            trigger = Some(start.unsigned_abs());
        }
        if !new_bytes && !(self.fin_at == Some(self.rcv_nxt) && !self.ended) {
            self.stats.duplicates += 1;
        }
        if self.fin_at == Some(self.rcv_nxt) && !self.ended {
            self.ended = true;
            self.rcv_nxt += 1;
        }
        let trigger = trigger.filter(|&t| t >= self.rcv_nxt);
        self.queue_ack(trigger, false);
    }

    /// Keeps out-of-order bytes (with SACK), merging blocks. Whether any of
    /// them was new.
    fn hold(&mut self, from: u64, bytes: &[u8]) -> bool {
        if !self.config.sack {
            return false;
        }
        let to = from + bytes.len() as u64;
        // The blocks that overlap or touch [from, to) become one.
        let touching: Vec<u64> = self
            .held
            .range(..=to)
            .filter(|(s, b)| *s + b.len() as u64 >= from)
            .map(|(&s, _)| s)
            .collect();
        let old: Vec<(u64, Vec<u8>)> = touching
            .into_iter()
            .filter_map(|s| self.held.remove(&s).map(|b| (s, b)))
            .collect();
        let (mut start, mut end, mut had) = (from, to, 0);
        for (s, b) in &old {
            let e = s + b.len() as u64;
            start = start.min(*s);
            end = end.max(e);
            had += e.min(to).saturating_sub((*s).max(from));
        }
        let at = |x: u64| usize::try_from(x - start).unwrap_or(usize::MAX);
        let mut merged = vec![0; at(end)];
        for (s, b) in &old {
            merged[at(*s)..at(*s) + b.len()].copy_from_slice(b);
        }
        merged[at(from)..at(to)].copy_from_slice(bytes);
        self.held.insert(start, merged);
        had < to - from
    }

    /// Moves held bytes that now follow RCV.NXT into the stream.
    fn pull_held(&mut self) {
        while let Some((&s, _)) = self.held.first_key_value() {
            if s > self.rcv_nxt {
                break;
            }
            let b = self.held.remove(&s).unwrap_or_default();
            let skip = usize::try_from(self.rcv_nxt - s).unwrap_or(usize::MAX);
            if skip < b.len() {
                self.unread.extend(&b[skip..]);
                self.rcv_nxt += (b.len() - skip) as u64;
            }
        }
    }

    /// The held block that contains `offset`, as (first offset, length).
    fn block_at(&self, offset: u64) -> Option<(u64, usize)> {
        let (&s, b) = self.held.range(..=offset).next_back()?;
        (offset < s + b.len() as u64).then_some((s, b.len()))
    }

    fn block(&self, start: u64, len: usize) -> SackBlock {
        let end = start + len as u64;
        // A block that ends at the FIN covers the FIN too.
        let right = if self.fin_at == Some(end) {
            end + 1
        } else {
            end
        };
        SackBlock {
            left: self.seq(start),
            right: self.seq(right),
        }
    }

    fn queue_ack(&mut self, trigger: Option<u64>, update: bool) {
        let mut chosen: Vec<(u64, usize)> = Vec::new();
        if self.config.sack {
            let first = trigger.and_then(|t| self.block_at(t));
            if let Some(b) = first {
                chosen.push(b);
            }
            let candidates: Vec<(u64, usize)> = self
                .recent
                .iter()
                .filter_map(|&r| self.block_at(r))
                .chain(self.held.iter().map(|(&s, b)| (s, b.len())))
                .collect();
            for b in candidates {
                if chosen.len() == MAX_SACK_BLOCKS {
                    break;
                }
                if !chosen.contains(&b) {
                    chosen.push(b);
                }
            }
            if let Some(t) = trigger.filter(|_| first.is_some()) {
                self.recent.insert(0, t);
            }
            let nxt = self.rcv_nxt;
            self.recent.retain(|&r| r >= nxt);
            self.recent.truncate(8);
        }
        let window = self.window();
        self.advertised = u64::from(window);
        self.stats.acks += 1;
        if update {
            self.stats.window_updates += 1;
        }
        let packet = Packet {
            conn: self.config.conn,
            seq: 0,
            ack: Some(self.seq(self.rcv_nxt)),
            window,
            fin: false,
            sack: chosen.iter().map(|&(s, l)| self.block(s, l)).collect(),
            payload: Vec::new(),
        };
        self.outbox.push_back(packet.encode());
    }

    /// Gives the application up to `buf.len()` bytes of the stream, in
    /// order; the number given.
    pub fn read(&mut self, buf: &mut [u8]) -> usize {
        let n = buf.len().min(self.unread.len());
        for (slot, byte) in buf.iter_mut().zip(self.unread.drain(..n)) {
            *slot = byte;
        }
        if n > 0 {
            let threshold = (self.config.recv_buffer as u64 / 2).min(self.config.mss as u64);
            if self.advertised < threshold
                && u64::from(self.window()) >= self.advertised + threshold
            {
                self.queue_ack(None, true);
            }
        }
        n
    }

    /// The next ACK to send, if any. Call it until it gives `None`.
    pub fn poll_transmit(&mut self, _now: Time) -> Option<Vec<u8>> {
        self.outbox.pop_front()
    }

    fn seq(&self, offset: u64) -> u32 {
        self.config.isn.wrapping_add(offset as u32)
    }
}
