//! A logical clock. Given.
//!
//! No test of this crate sleeps or reads the wall clock: time is a number
//! the test moves forward, so that a deadline, a commit time or the age of
//! a model is the same on every run and every machine. In your running
//! platform you pass real times instead (milliseconds since 1970-01-01 UTC),
//! and the code does not change.

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

/// Milliseconds since 1970-01-01 00:00 UTC, shared by every clone.
#[derive(Clone, Debug, Default)]
pub struct Clock(Arc<AtomicI64>);

impl Clock {
    /// A clock that reads `ms`.
    pub fn at(ms: i64) -> Clock {
        Clock(Arc::new(AtomicI64::new(ms)))
    }

    /// The time now, in milliseconds.
    pub fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    /// Move the clock forward by `ms` (a negative `ms` is ignored: logical
    /// time does not go back).
    pub fn advance(&self, ms: i64) {
        if ms > 0 {
            self.0.fetch_add(ms, Ordering::SeqCst);
        }
    }

    /// Set the clock to `ms`, if that is not earlier than it reads.
    pub fn set(&self, ms: i64) {
        self.0.fetch_max(ms, Ordering::SeqCst);
    }
}

/// Seconds since 1970-01-01 00:00 UTC of a date and time in UTC, for tests
/// and examples: `utc(2026, 12, 14, 7, 0)` is 2026-12-14T07:00:00Z.
pub fn utc(year: i64, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    // Howard Hinnant's days_from_civil, on the proleptic Gregorian calendar.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    days * 86_400 + i64::from(hour) * 3600 + i64::from(minute) * 60
}
