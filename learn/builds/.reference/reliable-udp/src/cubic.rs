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
    3.0 * (1.0 - beta) / (1.0 + beta)
}

/// K of Figure 2, in seconds: ∛((W_max − cwnd_epoch) / C), or zero when
/// `w_max` is not above `cwnd_epoch`. Windows in segments.
pub fn k(w_max: f64, cwnd_epoch: f64) -> f64 {
    if w_max <= cwnd_epoch {
        0.0
    } else {
        ((w_max - cwnd_epoch) / C).cbrt()
    }
}

/// W_cubic(t) of Figure 1, in segments, `t` and `k` in seconds.
pub fn w_cubic(t: f64, k: f64, w_max: f64) -> f64 {
    C * (t - k).powi(3) + w_max
}

/// CUBIC, by RFC 9438 section 4.
#[derive(Clone, Debug, PartialEq)]
pub struct Cubic {
    smss: f64,
    fast_convergence: bool,
    cwnd: f64,
    ssthresh: f64,
    w_max: f64,
    k: f64,
    cwnd_prior: f64,
    w_est: f64,
    alpha: f64,
    epoch: Option<Time>,
    /// The next stage takes K = 0 and W_max = cwnd_epoch.
    reset_origin: bool,
}

impl Cubic {
    pub fn new(mss: usize, fast_convergence: bool) -> Cubic {
        #[allow(clippy::cast_precision_loss)]
        let smss = mss as f64;
        #[allow(clippy::cast_precision_loss)]
        let cwnd = initial_window(mss) as f64 / smss;
        Cubic {
            smss,
            fast_convergence,
            cwnd,
            ssthresh: f64::INFINITY,
            w_max: 0.0,
            k: 0.0,
            cwnd_prior: 0.0,
            w_est: cwnd,
            alpha: alpha(BETA),
            epoch: None,
            reset_origin: true,
        }
    }

    /// The window, in segments.
    pub fn cwnd_segments(&self) -> f64 {
        self.cwnd
    }

    /// W_max, in segments.
    pub fn w_max(&self) -> f64 {
        self.w_max
    }

    /// K of the current stage, in seconds.
    pub fn k(&self) -> f64 {
        self.k
    }

    /// W_est, in segments.
    pub fn w_est(&self) -> f64 {
        self.w_est
    }

    /// When the current congestion avoidance stage began, if one has.
    pub fn epoch(&self) -> Option<Time> {
        self.epoch
    }

    fn start_epoch(&mut self, now: Time) {
        self.epoch = Some(now);
        if self.reset_origin {
            self.w_max = self.cwnd;
            self.reset_origin = false;
        }
        self.k = k(self.w_max, self.cwnd);
        self.w_est = self.cwnd;
    }

    fn reduce_ssthresh(&mut self, flight: usize) {
        #[allow(clippy::cast_precision_loss)]
        let flight = flight as f64 / self.smss;
        self.ssthresh = (flight * BETA).max(2.0);
    }
}

impl CongestionControl for Cubic {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn cwnd(&self) -> usize {
        (self.cwnd * self.smss) as usize
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn ssthresh(&self) -> usize {
        if self.ssthresh.is_finite() {
            (self.ssthresh * self.smss) as usize
        } else {
            usize::MAX
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn on_ack(&mut self, acked: usize, now: Time, srtt: Option<Duration>) {
        let segments = acked as f64 / self.smss;
        if self.cwnd <= self.ssthresh {
            self.cwnd += segments.min(1.0);
            return;
        }
        let epoch = match self.epoch {
            Some(epoch) => epoch,
            None => {
                self.start_epoch(now);
                now
            }
        };
        let t = now.since(epoch).as_secs_f64();
        let rtt = srtt.unwrap_or_default().as_secs_f64();
        self.w_est += self.alpha * segments / self.cwnd;
        if self.w_est >= self.cwnd_prior {
            self.alpha = 1.0;
        }
        if w_cubic(t, self.k, self.w_max) < self.w_est {
            self.cwnd = self.w_est;
        } else {
            let target = w_cubic(t + rtt, self.k, self.w_max).clamp(self.cwnd, 1.5 * self.cwnd);
            self.cwnd += (target - self.cwnd) / self.cwnd;
        }
    }

    fn on_fast_retransmit(&mut self, flight: usize, _now: Time) {
        self.w_max = if self.fast_convergence && self.cwnd < self.w_max {
            self.cwnd * (1.0 + BETA) / 2.0
        } else {
            self.cwnd
        };
        self.cwnd_prior = self.cwnd;
        self.reduce_ssthresh(flight);
        self.cwnd = self.ssthresh.max(2.0) + 3.0;
        self.alpha = alpha(BETA);
        self.epoch = None;
        self.reset_origin = false;
    }

    fn on_dup_ack(&mut self) {
        self.cwnd += 1.0;
    }

    #[allow(clippy::cast_precision_loss)]
    fn on_partial_ack(&mut self, acked: usize) {
        let segments = acked as f64 / self.smss;
        let back = if segments >= 1.0 { 1.0 } else { 0.0 };
        self.cwnd = (self.cwnd - segments + back).max(1.0);
    }

    fn on_recovery_end(&mut self, now: Time) {
        self.cwnd = self.ssthresh.max(2.0);
        self.start_epoch(now);
    }

    fn on_timeout(&mut self, flight: usize, repeated: bool, _now: Time) {
        if !repeated {
            self.cwnd_prior = self.cwnd;
            self.reduce_ssthresh(flight);
        }
        self.cwnd = 1.0;
        self.alpha = alpha(BETA);
        self.epoch = None;
        self.reset_origin = true;
    }
}
