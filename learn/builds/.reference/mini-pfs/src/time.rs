//! GIVEN: virtual time as a value. You do not write this module.
//!
//! Nothing in this crate reads a clock. The servers and the client are
//! given `now: Time` and say when their answer is ready as a `Time`; the
//! driver in `cluster.rs` moves virtual time from one event to the next.
//! A run of a cluster of twelve machines moving hundreds of megabytes takes
//! a fraction of a second of real time, and gives the same answer on every
//! machine.
//!
//! A `Time` counts whole nanoseconds from the start of a run. At 1.25 GB/s
//! a byte takes 0.8 ns, so transfer times are rounded up to the next
//! nanosecond ([`transfer_time`]).

use std::fmt;
use std::ops::{Add, AddAssign, Sub};
use std::time::Duration;

/// A moment, in whole nanoseconds since the start of a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(u64);

impl Time {
    /// The start of a run.
    pub const ZERO: Time = Time(0);

    pub const fn from_nanos(ns: u64) -> Time {
        Time(ns)
    }

    pub const fn from_micros(us: u64) -> Time {
        Time(us * 1_000)
    }

    pub const fn from_millis(ms: u64) -> Time {
        Time(ms * 1_000_000)
    }

    pub const fn from_secs(s: u64) -> Time {
        Time(s * 1_000_000_000)
    }

    pub const fn as_nanos(self) -> u64 {
        self.0
    }

    pub fn as_secs_f64(self) -> f64 {
        self.0 as f64 / 1e9
    }

    /// The time from `earlier` to `self`, or zero if `earlier` is later.
    pub fn since(self, earlier: Time) -> Duration {
        Duration::from_nanos(self.0.saturating_sub(earlier.0))
    }
}

/// A duration in whole nanoseconds, saturating.
pub fn nanos(d: Duration) -> u64 {
    u64::try_from(d.as_nanos()).unwrap_or(u64::MAX)
}

/// The time `bytes` take at `bytes_per_sec`, rounded up to a whole
/// nanosecond. A rate of zero is taken as infinitely fast.
pub fn transfer_time(bytes: u64, bytes_per_sec: u64) -> Duration {
    if bytes_per_sec == 0 {
        return Duration::ZERO;
    }
    let ns = (u128::from(bytes) * 1_000_000_000).div_ceil(u128::from(bytes_per_sec));
    Duration::from_nanos(u64::try_from(ns).unwrap_or(u64::MAX))
}

impl Add<Duration> for Time {
    type Output = Time;

    fn add(self, d: Duration) -> Time {
        Time(self.0.saturating_add(nanos(d)))
    }
}

impl AddAssign<Duration> for Time {
    fn add_assign(&mut self, d: Duration) {
        *self = *self + d;
    }
}

impl Sub for Time {
    type Output = Duration;

    /// The duration between two times, zero if the right one is later.
    fn sub(self, earlier: Time) -> Duration {
        self.since(earlier)
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}.{:09} s",
            self.0 / 1_000_000_000,
            self.0 % 1_000_000_000
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_is_in_whole_nanoseconds_and_saturates() {
        let t = Time::from_millis(1_500);
        assert_eq!(t.as_nanos(), 1_500_000_000);
        assert_eq!(t + Duration::from_nanos(7), Time::from_nanos(1_500_000_007));
        assert_eq!(Time::from_secs(2) - t, Duration::from_millis(500));
        assert_eq!(t - Time::from_secs(2), Duration::ZERO);
        assert_eq!(
            Time::from_nanos(u64::MAX) + Duration::from_secs(1),
            Time::from_nanos(u64::MAX)
        );
        let mut u = Time::ZERO;
        u += Duration::from_micros(3);
        assert_eq!(u, Time::from_micros(3));
        assert_eq!(
            format!("{}", Time::from_nanos(2_000_000_042)),
            "2.000000042 s"
        );
        assert!((Time::from_millis(250).as_secs_f64() - 0.25).abs() < 1e-12);
    }

    #[test]
    fn transfers_round_up_to_a_nanosecond() {
        // 1 MiB at 1.25 GB/s: 1 048 576 × 0.8 ns = 838 860.8 ns.
        assert_eq!(
            transfer_time(1 << 20, 1_250_000_000),
            Duration::from_nanos(838_861)
        );
        // 100 bytes at 500 MB/s: exactly 200 ns.
        assert_eq!(transfer_time(100, 500_000_000), Duration::from_nanos(200));
        assert_eq!(transfer_time(0, 1), Duration::ZERO);
        assert_eq!(transfer_time(5, 0), Duration::ZERO);
    }
}
