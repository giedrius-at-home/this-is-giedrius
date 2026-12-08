//! Keeps one core busy for a number of seconds (10 unless told otherwise),
//! then says how long it was really on a processor.
//!
//! ```text
//! spin 10
//! ```
//!
//! Alone on a core the two times agree. Inside a CPU quota they do not:
//!
//! ```text
//! systemd-run --user --scope -p CPUQuota=50% ./target/release/spin 10
//! ```
//!
//! Lessons: namespaces and cgroups, /proc and /sys.

use std::env;
use std::fs;
use std::hint::black_box;
use std::time::{Duration, Instant};

fn main() {
    let seconds = env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);
    let wall = Duration::from_secs(seconds);
    let start = Instant::now();
    let mut turns = 0u64;
    // Nothing but arithmetic: the loop never sleeps and never waits, so
    // whenever it is not running, something else decided that.
    while start.elapsed() < wall {
        for _ in 0..100_000 {
            turns = black_box(turns.wrapping_add(1));
        }
    }
    println!("{:.1} s by the clock", start.elapsed().as_secs_f64());
    match on_cpu() {
        Some(time) => println!("{:.1} s on a processor", time.as_secs_f64()),
        None => println!("no /proc/self/schedstat here: this part needs Linux"),
    }
}

/// How long this process has run on a processor so far. The kernel keeps
/// the count in nanoseconds, as the first number in `/proc/self/schedstat`.
fn on_cpu() -> Option<Duration> {
    let text = fs::read_to_string("/proc/self/schedstat").ok()?;
    let nanoseconds = text.split_whitespace().next()?.parse().ok()?;
    Some(Duration::from_nanos(nanoseconds))
}
