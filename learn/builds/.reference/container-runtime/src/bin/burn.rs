//! `burn`: spin for a while and say what share of a core it got.
//!
//! ```text
//! burn [SECONDS]
//! ```
//!
//! It runs a loop that does nothing for SECONDS of the clock on the
//! wall (5 if none is given), then reads from `/proc/self/stat` how
//! much processor time the kernel gave it, and prints both and their
//! ratio:
//!
//! ```text
//! 2.51 s of processor time in 5.00 s: 50% of a core
//! ```
//!
//! This program is given complete. It is a measuring tool, not part of
//! the build.

use std::time::{Duration, Instant};

/// The kernel reports processor time in ticks of 1/100 s to programs,
/// whatever its own timer does.
const TICKS_PER_SECOND: f64 = 100.0;

/// The processor time this process has used, in seconds: the 14th and
/// 15th fields of `/proc/self/stat` (user and kernel time). The fields
/// are counted after the command's name, which is in brackets and may
/// itself hold spaces.
fn processor_seconds() -> Option<f64> {
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let after_name = &stat[stat.rfind(')')? + 1..];
    let mut fields = after_name.split_whitespace();
    // `after_name` starts at the 3rd field, so the 14th is 11 further on.
    let user: f64 = fields.nth(11)?.parse().ok()?;
    let kernel: f64 = fields.next()?.parse().ok()?;
    Some((user + kernel) / TICKS_PER_SECOND)
}

fn main() {
    let seconds: f64 = match std::env::args().nth(1) {
        None => 5.0,
        Some(arg) => match arg.parse() {
            Ok(seconds) if seconds > 0.0 && seconds <= 600.0 => seconds,
            _ => {
                eprintln!("usage: burn [SECONDS]");
                std::process::exit(2);
            }
        },
    };

    let start = Instant::now();
    let limit = Duration::from_secs_f64(seconds);
    let mut turns: u64 = 0;
    while start.elapsed() < limit {
        // A stretch of work between two looks at the clock.
        for _ in 0..100_000 {
            turns = std::hint::black_box(turns.wrapping_add(1));
        }
    }
    let wall = start.elapsed().as_secs_f64();

    match processor_seconds() {
        Some(used) => println!(
            "{used:.2} s of processor time in {wall:.2} s: {:.0}% of a core",
            100.0 * used / wall
        ),
        None => {
            eprintln!("burn: /proc/self/stat could not be read");
            std::process::exit(1);
        }
    }
}
