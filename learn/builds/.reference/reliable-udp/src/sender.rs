//! Milestones 2 to 7: the sender, a state machine.
//!
//! The sender takes the application's bytes ([`Sender::write`],
//! [`Sender::close`]), the datagrams that come back
//! ([`Sender::on_datagram`]) and the expiry of its timer
//! ([`Sender::on_timeout`]), and gives datagrams to send
//! ([`Sender::poll_transmit`]) and the time its timer wants
//! ([`Sender::poll_timeout`]). It never reads a clock or touches a socket:
//! whoever drives it passes `now`. The simulator drives it in virtual
//! time; `net.rs` drives it over a real socket.
//!
//! # The stream
//!
//! The bytes written are numbered from the `Config`'s `isn`, one sequence
//! number each, modulo 2³²; after [`Sender::close`], the FIN takes the one
//! sequence number after the last byte. SND.UNA is the oldest sequence
//! number not yet acknowledged, SND.NXT the next one to send. A segment
//! is at most `mss` bytes, and the one that carries the last byte carries
//! the FIN if the stream is closed by then; otherwise the FIN goes alone.
//! A segment that is sent again is sent with the same bytes and flags as
//! the first time.
//!
//! # What may be sent (milestones 2, 5 and 6)
//!
//! The bytes in flight are SND.NXT − SND.UNA plus the bytes resent by
//! fast retransmit and SACK recovery in the current loss episode (below)
//! that are not yet acknowledged. They may not exceed the congestion
//! window, and SND.NXT may not pass the right edge of the receiver's
//! window, the acknowledgement number of the newest ACK that carried a
//! window plus that window (before any ACK: SND.UNA plus the `Config`'s
//! `recv_buffer`). Within those limits a new segment is sent when (RFC
//! 9293 section 3.8.6.2.1, the sender's silly window avoidance) it is
//! full-sized, or it carries all the data written and not yet sent, or
//! it is at least half the largest window the receiver has offered.
//!
//! When nothing is in flight and data waits that may not be sent, the
//! persist timer runs for one RTO; when it expires the RTO backs off and
//! the sender sends what the receiver's window allows, or, when the window
//! is zero, a **probe** of one byte beyond it (RFC 9293 section 3.8.6.1:
//! the first probe after a zero window has lasted an RTO, and the interval
//! growing exponentially). A probe is ordinary data once sent. While the
//! receiver's window is zero, a timeout resends the probe and backs off,
//! and is not a loss. An ACK that opens the window while a probe is still
//! unacknowledged makes the sender resend the probe's byte at once.
//!
//! # Acknowledgements (milestones 2 and 3)
//!
//! An ACK is acceptable if its acknowledgement number lies between SND.UNA
//! and the highest sequence number sent (inclusive); others are ignored.
//! The window of an acceptable ACK replaces the window the sender knows
//! when its acknowledgement number is at least that of the ACK the window
//! came from. (A simplification: this is RFC 9293 section 3.10.7.4's
//! SND.WL1 and SND.WL2 rule with the ACK's sequence number left out, which
//! is the same rule here because the receiver sends no data and every ACK
//! carries sequence number 0.) With SACK on, each block marks the segments it wholly
//! contains as received ("SACKed", RFC 2018 section 5); the highest SACKed
//! sequence number is remembered.
//!
//! An ACK that moves SND.UNA forward acknowledges new data. One that does
//! not is a **duplicate** (RFC 5681 section 2) when data is outstanding,
//! it carries no payload and no FIN, its acknowledgement number is
//! SND.UNA, its window is the window of the previous acceptable ACK, and
//! that window is not zero (an ACK of a zero window answers a probe).
//!
//! # Loss (milestones 3, 4 and 6)
//!
//! The third duplicate ACK in a row starts a **fast retransmit**, unless
//! SND.UNA has not yet reached `recover`, one past the highest sequence
//! number sent when the last fast retransmit or timeout happened (RFC
//! 6582's guard against cutting the window twice for one window of
//! losses). The test is RFC 6675's, SND.UNA ≥ `recover`, one byte looser
//! than RFC 6582's "ack_number - 1 > recover"; the tests do not tell the
//! two apart. The
//! sender tells the congestion control (with the bytes outstanding, sent
//! and not cumulatively acknowledged), sets `recover`, enters fast
//! recovery and resends the segment at SND.UNA at once, whatever the
//! window. Each further duplicate ACK during fast recovery is passed to
//! the congestion control.
//!
//! An ACK of new data during fast recovery is one of two kinds (RFC 6582,
//! NewReno, section 3.2 step 3). A **full ACK** reaches `recover`: fast
//! recovery ends, and the congestion control sets cwnd = ssthresh. A
//! **partial ACK** does not: the sender stays in fast recovery, tells the
//! congestion control (which deflates the window by the bytes acknowledged
//! and adds one SMSS back if they were at least one SMSS), and resends the
//! segment now at SND.UNA at once, whatever the window, unless it has
//! already been resent in this loss episode: the build's choice (RFC 6582
//! resends it whatever), which the tests do not check. With SACK on, that
//! segment is usually a hole already resent, and the partial ACK then
//! resends nothing more than SACK recovery does.
//!
//! Without SACK, the timer restarts on the first partial ACK of a fast
//! recovery, as step 3 asks, and not on the later ones: an exception to
//! rule 5.3 (below), the variant RFC 3782 called "Impatient". Otherwise a
//! recovery that repairs one segment a round trip would hold the timer
//! off for as many round trips as there are holes; with it, the timer
//! fires one RTO after the first partial ACK and the rest is sent again
//! from SND.UNA. With SACK on, every hole is known and resent as the
//! window allows, and every partial ACK restarts the timer, by rule 5.3
//! (RFC 6675, SACK's own recovery, keeps RFC 6298's timer).
//!
//! A **loss episode** lasts from a fast retransmit until SND.UNA reaches
//! `recover`. With SACK on, during the episode, every segment below the
//! highest SACKed sequence number that is not SACKed is a hole: holes are
//! resent, lowest first and each once in the episode, before any other
//! segment, when the window allows. Without SACK the sender knows of one
//! hole at a time, the one at SND.UNA.
//!
//! When the **retransmission timer** expires with data in flight (RFC 6298
//! section 5): the congestion control is told, the RTO backs off, the
//! SACK marks are forgotten (RFC 2018 section 5), `recover` is set, fast
//! recovery and the episode end, and SND.NXT goes back to SND.UNA: the
//! segment there is resent at once, and the segments after it are sent
//! again in order, as the window allows, except, with SACK on, those that
//! a later ACK SACKs again.
//!
//! # The timer (milestone 4)
//!
//! One timer serves both the retransmissions and the persist rule. When a
//! segment is sent and the timer is not running, it starts, to expire one
//! RTO later (rule 5.1). An ACK of new data restarts it (5.3), except,
//! without SACK, a second or later partial ACK in one fast recovery
//! (above), or stops it
//! when nothing remains in flight (5.2). An RTT sample is taken from an
//! ACK of new data: the time since the newest segment it acknowledges
//! whole was sent, when that segment was sent only once (Karn's rule,
//! section 3: no sample from a retransmitted segment). Older segments the
//! same ACK covers may have been resent: the ACK of a segment sent once
//! can come late, never early, so its sample is never too short. (Asking
//! that every byte acknowledged was sent once would take no sample at all
//! for as long as a timeout's resends are being acknowledged, and leave a
//! backed-off RTO in force for that long.)

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use crate::cc::{CongestionControl, controller};
use crate::config::Config;
use crate::rto::RtoEstimator;
use crate::time::Time;
use crate::wire::Packet;

/// What a sender did, counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SenderStats {
    /// Datagrams sent with data or a FIN.
    pub segments: u64,
    /// Of those, the ones that resent bytes sent before.
    pub retransmits: u64,
    /// Payload bytes resent.
    pub retransmitted_bytes: u64,
    /// Fast retransmits (third duplicate ACKs that started one).
    pub fast_retransmits: u64,
    /// Expiries of the retransmission timer that counted as a loss.
    pub timeouts: u64,
    /// Expiries of the persist timer.
    pub persists: u64,
    /// RTT samples taken.
    pub rtt_samples: u64,
    /// Datagrams that did not decode.
    pub malformed: u64,
}

/// A segment sent and not yet cumulatively acknowledged.
#[derive(Clone, Copy, Debug)]
struct Segment {
    len: u64,
    fin: bool,
    sent_at: Time,
    sends: u32,
    sacked: bool,
    /// Resent by fast retransmit or as a SACK hole in this episode.
    resent: bool,
    /// Resent by the retransmission timer.
    timer_resent: bool,
    probe: bool,
}

impl Segment {
    /// Sequence numbers it takes.
    fn span(&self) -> u64 {
        self.len + u64::from(self.fin)
    }
}

/// Why the segment at SND.UNA must go out at the next poll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Urgent {
    None,
    FastRetransmit,
    Timeout,
    /// The window is still zero: the probe again.
    Probe,
    /// The window opened: the probe's byte again, now as data.
    Reprobe,
}

/// The sending half of a connection.
pub struct Sender {
    config: Config,
    /// Bytes from offset `buf_start` on, written and not yet acknowledged.
    buf: VecDeque<u8>,
    buf_start: u64,
    written: u64,
    closed: bool,
    // Offsets from the isn: SND.UNA, SND.NXT, the highest sent.
    una: u64,
    nxt: u64,
    max_sent: u64,
    segments: BTreeMap<u64, Segment>,
    // The receiver's window: its right edge comes from `wnd_ack + wnd`.
    wnd: u64,
    wnd_ack: u64,
    max_wnd: u64,
    last_window: Option<u32>,
    dupacks: u32,
    in_recovery: bool,
    /// A partial ACK has come in this fast recovery.
    partial_seen: bool,
    episode: bool,
    recover: u64,
    extra: u64,
    highest_sacked: u64,
    urgent: Urgent,
    persist_fired: bool,
    rto: RtoEstimator,
    timer: Option<Time>,
    cc: Box<dyn CongestionControl>,
    stats: SenderStats,
}

impl Sender {
    /// A sender for `config`, with nothing written.
    pub fn new(config: &Config) -> Sender {
        Sender {
            config: config.clone(),
            buf: VecDeque::new(),
            buf_start: 0,
            written: 0,
            closed: false,
            una: 0,
            nxt: 0,
            max_sent: 0,
            segments: BTreeMap::new(),
            wnd: config.recv_buffer as u64,
            wnd_ack: 0,
            max_wnd: config.recv_buffer as u64,
            last_window: None,
            dupacks: 0,
            in_recovery: false,
            partial_seen: false,
            episode: false,
            recover: 0,
            extra: 0,
            highest_sacked: 0,
            urgent: Urgent::None,
            persist_fired: false,
            rto: RtoEstimator::from_config(config),
            timer: None,
            cc: controller(config.algorithm, config.mss),
            stats: SenderStats::default(),
        }
    }

    /// Appends `data` to the stream.
    ///
    /// # Panics
    ///
    /// After [`Sender::close`].
    pub fn write(&mut self, data: &[u8]) {
        assert!(!self.closed, "write after close");
        self.buf.extend(data);
        self.written += data.len() as u64;
    }

    /// Ends the stream: a FIN follows the last byte written.
    pub fn close(&mut self) {
        self.closed = true;
    }

    /// Whether the stream is closed and every byte and the FIN are
    /// acknowledged.
    pub fn is_done(&self) -> bool {
        self.closed && self.una == self.written + 1
    }

    /// The congestion window, in bytes.
    pub fn cwnd(&self) -> usize {
        self.cc.cwnd()
    }

    /// The slow start threshold, in bytes.
    pub fn ssthresh(&self) -> usize {
        self.cc.ssthresh()
    }

    /// The RTO now.
    pub fn rto(&self) -> Duration {
        self.rto.rto()
    }

    /// SRTT, once there has been a sample.
    pub fn srtt(&self) -> Option<Duration> {
        self.rto.srtt()
    }

    /// SND.UNA, as a sequence number.
    pub fn snd_una(&self) -> u32 {
        self.seq(self.una)
    }

    /// SND.NXT, as a sequence number.
    pub fn snd_nxt(&self) -> u32 {
        self.seq(self.nxt)
    }

    /// The bytes in flight, as "What may be sent" defines them.
    pub fn in_flight(&self) -> usize {
        usize::try_from(self.nxt - self.una + self.extra).unwrap_or(usize::MAX)
    }

    /// Whether the sender is in fast recovery.
    pub fn in_recovery(&self) -> bool {
        self.in_recovery
    }

    pub fn stats(&self) -> SenderStats {
        self.stats
    }

    /// When the timer expires, if it runs.
    pub fn poll_timeout(&self) -> Option<Time> {
        self.timer
    }

    /// Handles one datagram from the receiver.
    pub fn on_datagram(&mut self, datagram: &[u8], now: Time) {
        let packet = match Packet::decode(datagram) {
            Ok(p) => p,
            Err(_) => {
                self.stats.malformed += 1;
                return;
            }
        };
        if packet.conn != self.config.conn {
            return;
        }
        let Some(ack) = packet.ack else { return };
        let Some(ack) = self.offset(ack).filter(|&a| a <= self.max_sent) else {
            return;
        };

        let window_same = self.last_window == Some(packet.window);
        self.last_window = Some(packet.window);
        if ack >= self.wnd_ack {
            self.wnd = u64::from(packet.window);
            self.wnd_ack = ack;
            self.max_wnd = self.max_wnd.max(self.wnd);
        }
        if self.config.sack {
            for block in &packet.sack {
                let (Some(left), Some(right)) = (self.offset(block.left), self.offset(block.right))
                else {
                    continue;
                };
                let right = right.min(self.max_sent);
                if right <= left {
                    continue;
                }
                // Only segments wholly inside the block.
                for (start, seg) in self.segments.range_mut(left..right) {
                    if start + seg.span() <= right {
                        seg.sacked = true;
                    }
                }
                self.highest_sacked = self.highest_sacked.max(right);
            }
        }

        if ack > self.una {
            self.on_new_ack(ack, now);
        } else if ack == self.una
            && self.max_sent > self.una
            && packet.payload.is_empty()
            && !packet.fin
            && window_same
            && packet.window != 0
        {
            self.dupacks += 1;
            if self.in_recovery {
                self.cc.on_dup_ack();
            } else if self.dupacks == 3 && self.una >= self.recover {
                let flight = usize::try_from(self.max_sent - self.una).unwrap_or(usize::MAX);
                self.cc.on_fast_retransmit(flight, now);
                self.in_recovery = true;
                self.partial_seen = false;
                self.episode = true;
                self.recover = self.max_sent;
                self.urgent = Urgent::FastRetransmit;
                self.stats.fast_retransmits += 1;
            }
        }
        // An unacknowledged probe goes out again at once when the window
        // opens, and is data like any other from then on.
        if self.urgent == Urgent::None
            && self.wnd_ack + self.wnd > self.una
            && self.segments.get(&self.una).is_some_and(|s| s.probe)
        {
            self.urgent = Urgent::Reprobe;
        }
    }

    fn on_new_ack(&mut self, ack: u64, now: Time) {
        // The newest segment acknowledged whole: when it was sent, and
        // whether it was sent only once.
        let mut newest: Option<(Time, bool)> = None;
        while let Some((&start, &seg)) = self.segments.first_key_value() {
            if start + seg.span() <= ack {
                self.segments.remove(&start);
                if newest.is_none_or(|(t, _)| seg.sent_at >= t) {
                    newest = Some((seg.sent_at, seg.sends == 1));
                }
                if seg.resent {
                    self.extra = self.extra.saturating_sub(seg.len);
                }
            } else if start < ack {
                // Part of it arrived: what is left starts at the ACK.
                self.segments.remove(&start);
                let cut = ack - start;
                if seg.resent {
                    self.extra = self.extra.saturating_sub(cut.min(seg.len));
                }
                let rest = Segment {
                    len: seg.len.saturating_sub(cut),
                    ..seg
                };
                self.segments.insert(ack, rest);
                break;
            } else {
                break;
            }
        }
        if let Some((sent_at, true)) = newest {
            self.rto.on_sample(now - sent_at);
            self.stats.rtt_samples += 1;
        }

        let data_end = |x: u64| x.min(self.written);
        let acked = data_end(ack) - data_end(self.una);
        let drop = usize::try_from(data_end(ack).saturating_sub(self.buf_start)).unwrap_or(0);
        self.buf.drain(..drop.min(self.buf.len()));
        self.buf_start = self.buf_start.max(data_end(ack));
        self.una = ack;
        self.nxt = self.nxt.max(ack);
        self.highest_sacked = self.highest_sacked.max(ack);
        self.dupacks = 0;
        self.persist_fired = false;

        let mut restart = true;
        if self.in_recovery {
            if self.una >= self.recover {
                // A full ACK (RFC 6582 section 3.2 step 3).
                self.in_recovery = false;
                self.cc.on_recovery_end(now);
            } else {
                // A partial ACK: the next hole, at once.
                self.cc
                    .on_partial_ack(usize::try_from(acked).unwrap_or(usize::MAX));
                if self.segments.get(&self.una).is_some_and(|s| !s.resent) {
                    self.urgent = Urgent::FastRetransmit;
                }
                // Without SACK, only the first partial ACK restarts the
                // timer.
                restart = self.config.sack || !self.partial_seen;
                self.partial_seen = true;
            }
        } else if acked > 0 {
            let srtt = self.rto.srtt();
            self.cc
                .on_ack(usize::try_from(acked).unwrap_or(usize::MAX), now, srtt);
        }
        if self.episode && self.una >= self.recover {
            self.episode = false;
            self.extra = 0;
            for seg in self.segments.values_mut() {
                seg.resent = false;
            }
        }
        self.timer = if self.segments.is_empty() {
            None
        } else if restart || self.timer.is_none() {
            Some(now + self.rto.rto())
        } else {
            self.timer
        };
        if self.urgent == Urgent::FastRetransmit && !self.segments.contains_key(&self.una) {
            self.urgent = Urgent::None;
        }
    }

    /// Handles the expiry of the timer. Does nothing before the time
    /// [`Sender::poll_timeout`] gave.
    pub fn on_timeout(&mut self, now: Time) {
        if self.timer.is_none_or(|t| t > now) {
            return;
        }
        self.timer = None;
        let Some(&first) = self.segments.get(&self.una) else {
            // The persist timer.
            if self.segments.is_empty() && self.written > self.nxt {
                self.stats.persists += 1;
                self.persist_fired = true;
                self.rto.backoff();
            }
            return;
        };
        if first.probe && self.wnd_ack + self.wnd <= self.una {
            self.urgent = Urgent::Probe;
            self.rto.backoff();
            return;
        }
        self.stats.timeouts += 1;
        let flight = usize::try_from(self.max_sent - self.una).unwrap_or(usize::MAX);
        self.cc.on_timeout(flight, first.timer_resent, now);
        self.rto.backoff();
        for seg in self.segments.values_mut() {
            seg.sacked = false;
            seg.resent = false;
        }
        self.highest_sacked = self.una;
        self.extra = 0;
        self.episode = false;
        self.in_recovery = false;
        self.dupacks = 0;
        self.recover = self.max_sent;
        self.nxt = self.una;
        self.urgent = Urgent::Timeout;
    }

    /// The next datagram to send at `now`, if any. Call it until it gives
    /// `None`.
    pub fn poll_transmit(&mut self, now: Time) -> Option<Vec<u8>> {
        let urgent = std::mem::replace(&mut self.urgent, Urgent::None);
        if urgent != Urgent::None && self.segments.contains_key(&self.una) {
            let una = self.una;
            if urgent == Urgent::FastRetransmit {
                self.mark_resent(una);
            }
            if let Some(seg) = self.segments.get_mut(&una) {
                match urgent {
                    Urgent::Timeout => seg.timer_resent = true,
                    Urgent::Reprobe => seg.probe = false,
                    _ => {}
                }
            }
            return Some(self.send(una, now));
        }
        let cwnd = self.cc.cwnd() as u64;
        let flight = self.nxt - self.una + self.extra;
        let cwnd_room = cwnd.saturating_sub(flight);

        // SACK holes in a loss episode.
        if self.config.sack && self.episode {
            let hole = self
                .segments
                .range(self.una..self.highest_sacked.min(self.nxt))
                .find(|(_, s)| !s.sacked && !s.resent)
                .map(|(&start, &s)| (start, s.len));
            if let Some((start, len)) = hole {
                if len.max(1) > cwnd_room {
                    return None;
                }
                self.mark_resent(start);
                return Some(self.send(start, now));
            }
        }

        // After a timeout: what was sent before, again, in order.
        while let Some(&seg) = self.segments.get(&self.nxt) {
            if self.config.sack && seg.sacked {
                self.nxt += seg.span();
                continue;
            }
            if seg.span() > cwnd_room {
                return None;
            }
            let start = self.nxt;
            return Some(self.send(start, now));
        }

        // New data.
        let right_edge = self.wnd_ack + self.wnd;
        let rwnd_room = right_edge.saturating_sub(self.nxt);
        let avail = self.written.saturating_sub(self.nxt);
        if avail == 0 {
            if self.closed && self.nxt == self.written && self.max_sent <= self.written {
                if cwnd_room == 0 {
                    return None;
                }
                return Some(self.send_new(0, true, false, now));
            }
            return None;
        }
        let mss = self.config.mss as u64;
        if self.persist_fired && self.segments.is_empty() {
            self.persist_fired = false;
            let len = avail.min(mss).min(rwnd_room.max(1));
            let fin = self.closed && self.nxt + len == self.written;
            return Some(self.send_new(len, fin, rwnd_room == 0, now));
        }
        let room = cwnd_room.min(rwnd_room);
        let len = avail.min(mss).min(room);
        if len > 0 && (len == mss || len == avail || len >= self.max_wnd / 2) {
            let fin = self.closed && self.nxt + len == self.written;
            return Some(self.send_new(len, fin, false, now));
        }
        if self.segments.is_empty() && self.timer.is_none() {
            self.timer = Some(now + self.rto.rto());
        }
        None
    }

    fn mark_resent(&mut self, start: u64) {
        if let Some(seg) = self.segments.get_mut(&start)
            && !seg.resent
        {
            seg.resent = true;
            if start < self.nxt {
                self.extra += seg.len;
            }
        }
    }

    /// A new segment of `len` bytes at SND.NXT.
    fn send_new(&mut self, len: u64, fin: bool, probe: bool, now: Time) -> Vec<u8> {
        let start = self.nxt;
        self.segments.insert(
            start,
            Segment {
                len,
                fin,
                sent_at: now,
                sends: 0,
                sacked: false,
                resent: false,
                timer_resent: false,
                probe,
            },
        );
        self.send(start, now)
    }

    /// Sends the segment that starts at `start`, the first time or again.
    fn send(&mut self, start: u64, now: Time) -> Vec<u8> {
        let seg = self.segments.get_mut(&start).expect("a segment in flight");
        let again = start < self.max_sent;
        seg.sends += 1;
        seg.sent_at = now;
        let seg = *seg;
        let from = usize::try_from(start - self.buf_start).unwrap_or(usize::MAX);
        let len = usize::try_from(seg.len).unwrap_or(usize::MAX);
        let payload: Vec<u8> = self.buf.range(from..from + len).copied().collect();
        if start == self.nxt {
            self.nxt += seg.span();
        }
        self.max_sent = self.max_sent.max(start + seg.span());
        self.stats.segments += 1;
        if again {
            self.stats.retransmits += 1;
            self.stats.retransmitted_bytes += seg.len;
        }
        if self.timer.is_none() {
            self.timer = Some(now + self.rto.rto());
        }
        Packet {
            conn: self.config.conn,
            seq: self.seq(start),
            ack: None,
            window: 0,
            fin: seg.fin,
            sack: Vec::new(),
            payload,
        }
        .encode()
    }

    /// The sequence number of an offset.
    fn seq(&self, offset: u64) -> u32 {
        self.config.isn.wrapping_add(offset as u32)
    }

    /// The offset of a sequence number, taken as the one nearest SND.UNA,
    /// if it is not before SND.UNA.
    fn offset(&self, seq: u32) -> Option<u64> {
        let d = seq.wrapping_sub(self.seq(self.una)) as i32;
        u64::try_from(d).ok().map(|d| self.una + d)
    }
}
