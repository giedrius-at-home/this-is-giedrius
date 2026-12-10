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

/// The sending half of a connection.
pub struct Sender {
    // Your fields. It needs to hold the configuration, the bytes written
    // and not yet acknowledged, SND.UNA, SND.NXT and the highest sequence
    // number sent, the segments in flight (when each was last sent, how
    // often, whether SACKed), the receiver's window, the duplicate-ACK
    // count, the recovery state and `recover`, the RTO estimator, the
    // timer, the congestion control, and the counts.
}

impl Sender {
    /// A sender for `config`, with nothing written.
    pub fn new(config: &Config) -> Sender {
        todo!()
    }

    /// Appends `data` to the stream.
    ///
    /// # Panics
    ///
    /// After [`Sender::close`].
    pub fn write(&mut self, data: &[u8]) {
        todo!()
    }

    /// Ends the stream: a FIN follows the last byte written.
    pub fn close(&mut self) {
        todo!()
    }

    /// Whether the stream is closed and every byte and the FIN are
    /// acknowledged.
    pub fn is_done(&self) -> bool {
        todo!()
    }

    /// The congestion window, in bytes.
    pub fn cwnd(&self) -> usize {
        todo!()
    }

    /// The slow start threshold, in bytes.
    pub fn ssthresh(&self) -> usize {
        todo!()
    }

    /// The RTO now.
    pub fn rto(&self) -> Duration {
        todo!()
    }

    /// SRTT, once there has been a sample.
    pub fn srtt(&self) -> Option<Duration> {
        todo!()
    }

    /// SND.UNA, as a sequence number.
    pub fn snd_una(&self) -> u32 {
        todo!()
    }

    /// SND.NXT, as a sequence number.
    pub fn snd_nxt(&self) -> u32 {
        todo!()
    }

    /// The bytes in flight, as "What may be sent" defines them.
    pub fn in_flight(&self) -> usize {
        todo!()
    }

    /// Whether the sender is in fast recovery.
    pub fn in_recovery(&self) -> bool {
        todo!()
    }

    pub fn stats(&self) -> SenderStats {
        todo!()
    }

    /// When the timer expires, if it runs.
    pub fn poll_timeout(&self) -> Option<Time> {
        todo!()
    }

    /// Handles one datagram from the receiver.
    pub fn on_datagram(&mut self, datagram: &[u8], now: Time) {
        todo!()
    }

    /// Handles the expiry of the timer. Does nothing before the time
    /// [`Sender::poll_timeout`] gave.
    pub fn on_timeout(&mut self, now: Time) {
        todo!()
    }

    /// The next datagram to send at `now`, if any. Call it until it gives
    /// `None`.
    pub fn poll_transmit(&mut self, now: Time) -> Option<Vec<u8>> {
        todo!()
    }
}
