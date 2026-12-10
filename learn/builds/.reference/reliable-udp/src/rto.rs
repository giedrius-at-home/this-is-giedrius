//! Milestone 4: the retransmission timeout, by RFC 6298.
//!
//! The estimator keeps SRTT and RTTVAR from the round-trip samples the
//! sender gives it and says what the RTO is. It does not decide which
//! samples are valid (Karn's rule) or when the timer runs: the sender
//! does that, by RFC 6298 sections 3 and 5.
//!
//! The arithmetic is in whole microseconds, the granularity G of this
//! transport's clock, rounding down at each division:
//!
//! - before any sample, the RTO is the initial one (rule 2.1);
//! - the first sample R sets SRTT = R and RTTVAR = R/2 (rule 2.2);
//! - each later sample R' sets RTTVAR = (3 × RTTVAR + |SRTT − R'|)/4 and
//!   then SRTT = (7 × SRTT + R')/8, which are rule 2.3 with α = 1/8 and
//!   β = 1/4, in that order: RTTVAR uses the SRTT of before the sample;
//! - after each sample the RTO is SRTT + max(G, 4 × RTTVAR) (rules 2.2,
//!   2.3 and section 4), then raised to the least RTO (rule 2.4) and
//!   lowered to the greatest (rule 2.5);
//! - a backoff doubles the RTO, lowered to the greatest (rule 5.5). It
//!   lasts until the next sample computes the RTO afresh, as the note at
//!   the end of RFC 6298 section 5 says.

use std::time::Duration;

use crate::config::Config;

/// The clock granularity G: one microsecond.
pub const GRANULARITY: Duration = Duration::from_micros(1);

/// SRTT, RTTVAR and the RTO of RFC 6298.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RtoEstimator {
    srtt: Option<Duration>,
    rttvar: Duration,
    rto: Duration,
    min: Duration,
    max: Duration,
}

impl RtoEstimator {
    /// An estimator with no sample yet, whose RTO is `initial`.
    pub fn new(initial: Duration, min: Duration, max: Duration) -> RtoEstimator {
        RtoEstimator {
            srtt: None,
            rttvar: Duration::ZERO,
            rto: initial,
            min,
            max,
        }
    }

    /// The estimator a [`Config`] asks for.
    pub fn from_config(config: &Config) -> RtoEstimator {
        RtoEstimator::new(config.rto_initial, config.rto_min, config.rto_max)
    }

    /// Takes one round-trip sample.
    pub fn on_sample(&mut self, r: Duration) {
        let r = whole(r);
        match self.srtt {
            None => {
                self.srtt = Some(r);
                self.rttvar = Duration::from_micros(whole_us(r) / 2);
            }
            Some(srtt) => {
                let (s, v, x) = (whole_us(srtt), whole_us(self.rttvar), whole_us(r));
                let rttvar = (3 * v + s.abs_diff(x)) / 4;
                let srtt = (7 * s + x) / 8;
                self.rttvar = Duration::from_micros(rttvar);
                self.srtt = Some(Duration::from_micros(srtt));
            }
        }
        let srtt = self.srtt.unwrap_or_default();
        let rto = srtt + GRANULARITY.max(4 * self.rttvar);
        self.rto = rto.max(self.min).min(self.max);
    }

    /// Doubles the RTO, up to the greatest (rule 5.5).
    pub fn backoff(&mut self) {
        self.rto = (2 * self.rto).min(self.max);
    }

    /// The RTO now.
    pub fn rto(&self) -> Duration {
        self.rto
    }

    /// SRTT, once there has been a sample.
    pub fn srtt(&self) -> Option<Duration> {
        self.srtt
    }

    /// RTTVAR (zero before the first sample).
    pub fn rttvar(&self) -> Duration {
        self.rttvar
    }
}

fn whole_us(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

fn whole(d: Duration) -> Duration {
    Duration::from_micros(whole_us(d))
}
