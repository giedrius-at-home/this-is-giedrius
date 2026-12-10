//! Milestone 7: CUBIC, by RFC 9438 section 4, behind the same trait.
//!
//! RFC 9438 counts windows in segments and time in seconds (section
//! 4.1); so does [`Cubic`] inside, in `f64`, and [`CongestionControl::cwnd`]
//! gives bytes, the window in segments times SMSS, rounded down.
//!
//! - **Constants.** C = 0.4 (section 5.1: "C SHOULD be set to 0.4"),
//!   β_cubic = 0.7 (section 4.6), and α_cubic = 3 × (1 − β_cubic) /
//!   (1 + β_cubic) (section 4.3).
//! - **Slow start** is Reno's: the initial window of RFC 5681 equation 1,
//!   ssthresh unlimited, and cwnd += min(N, SMSS) for each ACK while cwnd
//!   is no more than ssthresh: RFC 9438 section 4.10, "When cwnd is no
//!   more than ssthresh, CUBIC MUST employ a slow start algorithm", so at
//!   cwnd = ssthresh too (where Reno, as RFC 5681 allows, takes congestion
//!   avoidance). The first ACK after fast recovery, which leaves cwnd =
//!   ssthresh, is therefore one of slow start.
//! - **A congestion event** (the third duplicate ACK; section 4.6, Figure
//!   5, with fast convergence by section 4.7 first): W_max = cwnd ×
//!   (1 + β_cubic) / 2 if fast convergence is on and cwnd < W_max, else
//!   W_max = cwnd; cwnd_prior = cwnd; ssthresh = max(flight × β_cubic, 2)
//!   in segments; cwnd = max(ssthresh, 2). Fast recovery is RFC 5681's
//!   with RFC 6582's partial ACKs (section 4.2: CUBIC "does not make any
//!   changes to the TCP Fast Recovery and Fast Retransmit algorithms"):
//!   cwnd = ssthresh + 3 segments on entering it, one more for each
//!   further duplicate ACK, less the segments a partial ACK acknowledges
//!   (plus one back if it acknowledged at least one, never below one),
//!   and ssthresh when it ends.
//! - **A congestion avoidance stage** starts when fast recovery ends, or,
//!   after a timeout or a slow start that ended without a loss, at the
//!   first ACK with cwnd > ssthresh. At its start: t_epoch = now,
//!   cwnd_epoch = cwnd, W_est = cwnd_epoch (section 4.3), and K by Figure
//!   2, K = ∛((W_max − cwnd_epoch) / C) (zero if W_max ≤ cwnd_epoch).
//!   After a timeout, or without any loss yet, K = 0 and W_max =
//!   cwnd_epoch (section 4.8).
//! - **On each ACK of new data in congestion avoidance** (sections 4.2 to
//!   4.5), with t = now − t_epoch in seconds and RTT the sender's SRTT
//!   (zero without one):
//!   W_est += α_cubic × segments_acked / cwnd (Figure 4), and α_cubic
//!   becomes 1 once W_est ≥ cwnd_prior;
//!   W_cubic(t) = C × (t − K)³ + W_max (Figure 1);
//!   if W_cubic(t) < W_est, cwnd = W_est (the Reno-friendly region);
//!   otherwise target = W_cubic(t + RTT), held between cwnd and
//!   1.5 × cwnd, and cwnd += (target − cwnd) / cwnd (the concave and
//!   convex regions).
//! - **A timeout** (section 4.8): cwnd_prior = cwnd; ssthresh =
//!   max(flight × β_cubic, 2) segments unless the segment had already been
//!   resent by the timer (RFC 5681's rule); cwnd = 1 segment; slow start
//!   follows.
//!
//! Left out, and not tested: HyStart++ (section 4.10 SHOULD), the undo of
//! spurious events (section 4.9 MAY), and the application-limited rule
//! of section 5.8.

use std::time::Duration;

use crate::cc::{CongestionControl, initial_window};
use crate::time::Time;

/// C, in segments per second³ (RFC 9438 section 5.1).
pub const C: f64 = 0.4;
/// β_cubic (section 4.6).
pub const BETA: f64 = 0.7;

/// α_cubic for a β (section 4.3): 3 × (1 − β) / (1 + β).
pub fn alpha(beta: f64) -> f64 {
    todo!()
}

/// K of Figure 2, in seconds: ∛((W_max − cwnd_epoch) / C), or zero when
/// `w_max` is not above `cwnd_epoch`. Windows in segments.
pub fn k(w_max: f64, cwnd_epoch: f64) -> f64 {
    todo!()
}

/// W_cubic(t) of Figure 1, in segments, `t` and `k` in seconds.
pub fn w_cubic(t: f64, k: f64, w_max: f64) -> f64 {
    todo!()
}

/// CUBIC, by RFC 9438 section 4.
#[derive(Clone, Debug, PartialEq)]
pub struct Cubic {
    // Your fields. It needs to hold SMSS; cwnd, ssthresh, W_max, K,
    // cwnd_prior, W_est and α_cubic, in segments and seconds as f64; when
    // the current stage began; and whether the next stage starts with K = 0.
}

impl Cubic {
    pub fn new(mss: usize, fast_convergence: bool) -> Cubic {
        todo!()
    }

    /// The window, in segments.
    pub fn cwnd_segments(&self) -> f64 {
        todo!()
    }

    /// W_max, in segments.
    pub fn w_max(&self) -> f64 {
        todo!()
    }

    /// K of the current stage, in seconds.
    pub fn k(&self) -> f64 {
        todo!()
    }

    /// W_est, in segments.
    pub fn w_est(&self) -> f64 {
        todo!()
    }

    /// When the current congestion avoidance stage began, if one has.
    pub fn epoch(&self) -> Option<Time> {
        todo!()
    }
}

impl CongestionControl for Cubic {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn cwnd(&self) -> usize {
        todo!()
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn ssthresh(&self) -> usize {
        todo!()
    }

    #[allow(clippy::cast_precision_loss)]
    fn on_ack(&mut self, acked: usize, now: Time, srtt: Option<Duration>) {
        todo!()
    }

    fn on_fast_retransmit(&mut self, flight: usize, _now: Time) {
        todo!()
    }

    fn on_dup_ack(&mut self) {
        todo!()
    }

    #[allow(clippy::cast_precision_loss)]
    fn on_partial_ack(&mut self, acked: usize) {
        todo!()
    }

    fn on_recovery_end(&mut self, now: Time) {
        todo!()
    }

    fn on_timeout(&mut self, flight: usize, repeated: bool, _now: Time) {
        todo!()
    }
}
