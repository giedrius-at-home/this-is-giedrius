//! GIVEN: time as a value. You do not write this module.
//!
//! The sender and the receiver never read a clock. Every function that
//! needs the time takes `now: Time`, and every timer they want is a
//! `Time` they return. In the simulator `now` is virtual: a test runs a
//! minute of a lossy link in a fraction of a second, and the same run
//! gives the same answer on any machine. In `src/main.rs` and `net.rs`
//! it is the time since the program started.
//!
//! A `Time` counts whole microseconds from an origin the caller chooses.
//! One microsecond is therefore the clock granularity G of RFC 6298
//! section 4.

use std::fmt;
use std::ops::{Add, AddAssign, Sub};
use std::time::Duration;

/// A moment, in whole microseconds since an origin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(u64);

impl Time {
    /// The origin.
    pub const ZERO: Time = Time(0);

    pub const fn from_micros(us: u64) -> Time {
        Time(us)
    }

    pub const fn from_millis(ms: u64) -> Time {
        Time(ms * 1_000)
    }

    pub const fn from_secs(s: u64) -> Time {
        Time(s * 1_000_000)
    }

    pub const fn as_micros(self) -> u64 {
        self.0
    }

    #[allow(clippy::cast_precision_loss)]
    pub fn as_secs_f64(self) -> f64 {
        self.0 as f64 / 1e6
    }

    /// The time from `earlier` to `self`, or zero if `earlier` is later.
    pub fn since(self, earlier: Time) -> Duration {
        Duration::from_micros(self.0.saturating_sub(earlier.0))
    }
}

/// A duration in whole microseconds, saturating.
pub fn micros(d: Duration) -> u64 {
    u64::try_from(d.as_micros()).unwrap_or(u64::MAX)
}

impl Add<Duration> for Time {
    type Output = Time;

    fn add(self, d: Duration) -> Time {
        Time(self.0.saturating_add(micros(d)))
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
        write!(f, "{}.{:06} s", self.0 / 1_000_000, self.0 % 1_000_000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_is_in_whole_microseconds_and_saturates() {
        let t = Time::from_millis(1_500);
        assert_eq!(t.as_micros(), 1_500_000);
        assert_eq!(t + Duration::from_micros(7), Time::from_micros(1_500_007));
        // A nanosecond is below the granularity and is dropped.
        assert_eq!(t + Duration::from_nanos(999), t);
        assert_eq!(Time::from_secs(2) - t, Duration::from_millis(500));
        assert_eq!(t - Time::from_secs(2), Duration::ZERO);
        assert_eq!(
            Time::from_micros(u64::MAX) + Duration::from_secs(1),
            Time::from_micros(u64::MAX)
        );
        let mut u = Time::ZERO;
        u += Duration::from_millis(3);
        assert_eq!(u, Time::from_millis(3));
        assert_eq!(format!("{}", Time::from_micros(2_000_042)), "2.000042 s");
        assert!((Time::from_millis(250).as_secs_f64() - 0.25).abs() < 1e-12);
    }
}
