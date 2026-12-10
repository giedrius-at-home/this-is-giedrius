//! Time, given: a trait with a real clock and a virtual one.
//!
//! Everything that schedules asks a [`Clock`] what time it is and asks it
//! to wait, and never calls `Instant::now` or `thread::sleep` itself. On
//! the [`RealClock`] that is time as the machine keeps it. On the
//! [`VirtualClock`] time stands still until someone moves it, and waiting
//! moves it at once to the instant waited for: a replay of a minute of
//! arrivals takes no time, and it decides the same batches on every run,
//! on any machine, however busy. That is what makes the scheduling tests
//! exact.
//!
//! Times are whole microseconds since the clock started, in a `u64`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// One millisecond, in the clock's microseconds.
pub const MS: u64 = 1_000;
/// One second, in the clock's microseconds.
pub const SECOND: u64 = 1_000_000;

/// A source of time that can also be waited on.
pub trait Clock: Send + Sync {
    /// Microseconds since the clock started.
    fn now(&self) -> u64;

    /// Returns at `t` or later: at once if `t` has passed.
    fn sleep_until(&self, t: u64);
}

/// The machine's monotonic clock.
#[derive(Clone, Copy, Debug)]
pub struct RealClock {
    start: Instant,
}

impl RealClock {
    /// A clock that reads 0 now.
    pub fn new() -> RealClock {
        RealClock {
            start: Instant::now(),
        }
    }
}

impl Default for RealClock {
    fn default() -> RealClock {
        RealClock::new()
    }
}

impl Clock for RealClock {
    fn now(&self) -> u64 {
        self.start.elapsed().as_micros() as u64
    }

    fn sleep_until(&self, t: u64) {
        loop {
            let now = self.now();
            if now >= t {
                return;
            }
            std::thread::sleep(Duration::from_micros(t - now));
        }
    }
}

/// A clock that moves only when it is told to, or waited on. Its clones
/// share one time.
#[derive(Clone, Debug, Default)]
pub struct VirtualClock {
    now: Arc<AtomicU64>,
}

impl VirtualClock {
    /// A clock at 0.
    pub fn new() -> VirtualClock {
        VirtualClock::default()
    }

    /// A clock at `t`.
    pub fn starting_at(t: u64) -> VirtualClock {
        let clock = VirtualClock::new();
        clock.set(t);
        clock
    }

    /// Moves the clock to `t`.
    ///
    /// # Panics
    ///
    /// When `t` is before the clock's time: time does not go back.
    pub fn set(&self, t: u64) {
        let was = self.now.fetch_max(t, Ordering::SeqCst);
        assert!(was <= t, "the clock cannot go back from {was} to {t}");
    }

    /// Moves the clock on by `d`.
    pub fn advance(&self, d: u64) {
        self.now.fetch_add(d, Ordering::SeqCst);
    }
}

impl Clock for VirtualClock {
    fn now(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }

    /// Moves the clock to `t` if it is earlier, and returns at once.
    fn sleep_until(&self, t: u64) {
        self.now.fetch_max(t, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_virtual_clock_jumps_and_never_goes_back() {
        let clock = VirtualClock::starting_at(5 * MS);
        let shared = clock.clone();
        clock.sleep_until(2 * MS);
        assert_eq!(shared.now(), 5 * MS, "waiting for the past does nothing");
        clock.sleep_until(SECOND);
        assert_eq!(shared.now(), SECOND);
        shared.advance(7);
        assert_eq!(clock.now(), SECOND + 7);
    }

    #[test]
    #[should_panic(expected = "cannot go back")]
    fn a_virtual_clock_refuses_to_go_back() {
        VirtualClock::starting_at(10).set(9);
    }

    #[test]
    fn a_real_clock_moves_forward() {
        let clock = RealClock::new();
        let a = clock.now();
        clock.sleep_until(a + 2 * MS);
        assert!(clock.now() >= a + 2 * MS);
    }
}
