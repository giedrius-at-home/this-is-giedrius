//! Milestone 6: congestion control, and Reno by RFC 5681.
//!
//! A [`CongestionControl`] owns `cwnd` and `ssthresh`, in bytes, and
//! nothing else: the sender tells it what happened, and asks it how much
//! may be in flight. The sender decides what a new ACK, a duplicate ACK
//! and a timeout are; the controller decides what they do to the window.
//! Each method says when the sender calls it.
//!
//! [`Reno`] is RFC 5681 section 3, with SMSS the MSS of the `Config`:
//!
//! - the initial window is equation 1's upper bound: 4 × SMSS if SMSS is
//!   at most 1 095 bytes, 3 × SMSS up to 2 190, and 2 × SMSS above; the
//!   initial ssthresh is as high as it goes (`usize::MAX`);
//! - slow start while cwnd < ssthresh: cwnd += min(N, SMSS) for an ACK of
//!   N new bytes (equation 2);
//! - congestion avoidance otherwise: cwnd += SMSS × SMSS / cwnd, in whole
//!   bytes rounded down, and at least 1 (equation 3 and its note);
//! - fast retransmit and fast recovery (section 3.2): on the third
//!   duplicate ACK, ssthresh = max(FlightSize / 2, 2 × SMSS) (equation 4)
//!   and cwnd = ssthresh + 3 × SMSS; each further duplicate ACK adds
//!   SMSS; a partial ACK (RFC 6582 section 3.2 step 3, below) deflates
//!   the window; the full ACK that ends recovery sets cwnd = ssthresh
//!   (RFC 6582's option (2)), with no burst limit (RFC 6582 section 6
//!   suggests one);
//! - a timeout: ssthresh by equation 4, unless the segment had already
//!   been resent by the timer, when ssthresh is held; and cwnd = 1 × SMSS,
//!   the loss window.
//!
//! A **partial ACK** is an ACK of new data during fast recovery that does
//! not reach `recover` (RFC 6582, NewReno): cwnd is deflated by the bytes
//! it acknowledges, and SMSS is added back if it acknowledged at least
//! SMSS; the window never goes below one SMSS (a floor of this build's,
//! which the RFC does not state).
//!
//! RFC 5681 section 3.1 lets cwnd = ssthresh be either slow start or
//! congestion avoidance; for Reno this transport takes congestion
//! avoidance (CUBIC, by RFC 9438, takes slow start: see `cubic`). It does not do
//! limited transmit (RFC 3042), which step 1 of section 3.2 says it
//! SHOULD: that is left out, and not tested.

use std::time::Duration;

use crate::config::Algorithm;
use crate::cubic::Cubic;
use crate::time::Time;

/// The window a sender may have in flight, and how events change it.
pub trait CongestionControl {
    /// Bytes that may be in flight now.
    fn cwnd(&self) -> usize;

    /// The slow start threshold, in bytes.
    fn ssthresh(&self) -> usize;

    /// An ACK of `acked` new bytes outside fast recovery, at `now`, with
    /// the sender's SRTT if it has one.
    fn on_ack(&mut self, acked: usize, now: Time, srtt: Option<Duration>);

    /// The third duplicate ACK: the sender is about to resend the first
    /// unacknowledged segment, with `flight` bytes outstanding (sent and
    /// not cumulatively acknowledged).
    fn on_fast_retransmit(&mut self, flight: usize, now: Time);

    /// A further duplicate ACK during fast recovery.
    fn on_dup_ack(&mut self);

    /// A partial ACK during fast recovery: an ACK of `acked` new bytes
    /// that does not reach `recover`. Fast recovery goes on.
    fn on_partial_ack(&mut self, acked: usize);

    /// The full ACK, the first ACK of new data that reaches `recover`
    /// after a fast retransmit: fast recovery ends.
    fn on_recovery_end(&mut self, now: Time);

    /// The retransmission timer expired with `flight` bytes outstanding.
    /// `repeated` says the segment it resends had already been resent by
    /// the timer.
    fn on_timeout(&mut self, flight: usize, repeated: bool, now: Time);
}

/// The controller an [`Algorithm`] names, for segments of `mss` bytes.
pub fn controller(algorithm: Algorithm, mss: usize) -> Box<dyn CongestionControl> {
    match algorithm {
        Algorithm::Fixed(window) => Box::new(Fixed::new(window, mss)),
        Algorithm::Reno => Box::new(Reno::new(mss)),
        Algorithm::Cubic { fast_convergence } => Box::new(Cubic::new(mss, fast_convergence)),
    }
}

/// RFC 5681 equation 1: the initial window for segments of `smss` bytes.
pub fn initial_window(smss: usize) -> usize {
    if smss > 2_190 {
        2 * smss
    } else if smss > 1_095 {
        3 * smss
    } else {
        4 * smss
    }
}

/// A fixed window, for the milestones before congestion control: always
/// `window` bytes, except one segment from a timeout until the next ACK
/// of new data. Its ssthresh is `usize::MAX`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fixed {
    window: usize,
    mss: usize,
    after_timeout: bool,
}

impl Fixed {
    pub fn new(window: usize, mss: usize) -> Fixed {
        Fixed {
            window,
            mss,
            after_timeout: false,
        }
    }
}

impl CongestionControl for Fixed {
    fn cwnd(&self) -> usize {
        if self.after_timeout {
            self.mss
        } else {
            self.window
        }
    }

    fn ssthresh(&self) -> usize {
        usize::MAX
    }

    fn on_ack(&mut self, _acked: usize, _now: Time, _srtt: Option<Duration>) {
        self.after_timeout = false;
    }

    fn on_fast_retransmit(&mut self, _flight: usize, _now: Time) {}

    fn on_dup_ack(&mut self) {}

    fn on_partial_ack(&mut self, _acked: usize) {}

    fn on_recovery_end(&mut self, _now: Time) {
        self.after_timeout = false;
    }

    fn on_timeout(&mut self, _flight: usize, _repeated: bool, _now: Time) {
        self.after_timeout = true;
    }
}

/// Reno, by RFC 5681.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reno {
    smss: usize,
    cwnd: usize,
    ssthresh: usize,
}

impl Reno {
    /// A new connection's controller: the initial window and an unlimited
    /// ssthresh.
    pub fn new(mss: usize) -> Reno {
        Reno {
            smss: mss,
            cwnd: initial_window(mss),
            ssthresh: usize::MAX,
        }
    }

    /// Equation 4.
    fn half(&self, flight: usize) -> usize {
        (flight / 2).max(2 * self.smss)
    }
}

impl CongestionControl for Reno {
    fn cwnd(&self) -> usize {
        self.cwnd
    }

    fn ssthresh(&self) -> usize {
        self.ssthresh
    }

    fn on_ack(&mut self, acked: usize, _now: Time, _srtt: Option<Duration>) {
        if self.cwnd < self.ssthresh {
            self.cwnd += acked.min(self.smss);
        } else {
            self.cwnd += (self.smss * self.smss / self.cwnd).max(1);
        }
    }

    fn on_fast_retransmit(&mut self, flight: usize, _now: Time) {
        self.ssthresh = self.half(flight);
        self.cwnd = self.ssthresh + 3 * self.smss;
    }

    fn on_dup_ack(&mut self) {
        self.cwnd += self.smss;
    }

    fn on_partial_ack(&mut self, acked: usize) {
        let back = if acked >= self.smss { self.smss } else { 0 };
        self.cwnd = (self.cwnd.saturating_sub(acked) + back).max(self.smss);
    }

    fn on_recovery_end(&mut self, _now: Time) {
        self.cwnd = self.ssthresh;
    }

    fn on_timeout(&mut self, flight: usize, repeated: bool, _now: Time) {
        if !repeated {
            self.ssthresh = self.half(flight);
        }
        self.cwnd = self.smss;
    }
}
