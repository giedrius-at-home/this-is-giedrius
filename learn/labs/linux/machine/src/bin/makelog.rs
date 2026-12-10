//! Writes a web server's access log to standard output: 300 000 lines, the
//! same on every machine and every run.
//!
//! ```text
//! ./target/release/makelog > access.log
//! ```
//!
//! A line has six fields with one space between them:
//!
//! ```text
//! 2026-03-02T09:00:02Z 10.0.0.11 GET /api/items 200 1499
//! time                 client    method path    status bytes
//! ```
//!
//! Lesson: the shell.

use std::io::{self, BufWriter, ErrorKind, Write};

const LINES: u64 = 300_000;
const PATHS: [&str; 6] = [
    "/",
    "/api/items",
    "/api/items/search",
    "/api/login",
    "/static/app.js",
    "/health",
];

/// A fixed pseudo-random generator (SplitMix64). The same seed always
/// gives the same numbers, so the log never changes.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number from 0 to `n` − 1.
    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }
}

/// The whole log, written to `out`. Learn's own tests call this too, to
/// check the counts the lab quotes.
pub fn write_log(out: &mut impl Write) -> io::Result<()> {
    let mut rng = Rng(2026);
    // Seconds since midnight of 2 March. The first request comes at 09:00,
    // and each one 0 to 2 seconds after the one before.
    let mut seconds = 9 * 3600;
    for _ in 0..LINES {
        seconds += rng.below(3);
        let (day, s) = (2 + seconds / 86_400, seconds % 86_400);
        let (hour, minute, second) = (s / 3600, s / 60 % 60, s % 60);

        // A few clients send most of the requests: the cube of an even
        // draw crowds the low numbers. Whole-number arithmetic only, so
        // every machine draws the same of the 200 clients.
        let u = rng.below(1000);
        let busy = u * u * u * 200 / 1_000_000_000;
        // Spread the busy ones over the address range.
        let client = (busy * 37 + 11) % 200;
        let (net, host) = (client / 50, 10 + client % 50);

        let path = PATHS[rng.below(6) as usize];
        let status = match rng.below(100) {
            0..=1 => 500,
            2..=6 => 404,
            _ => 200,
        };
        let bytes = 200 + rng.below(4000);
        writeln!(
            out,
            "2026-03-{day:02}T{hour:02}:{minute:02}:{second:02}Z 10.0.{net}.{host} GET {path} {status} {bytes}"
        )?;
    }
    out.flush()
}

fn main() -> io::Result<()> {
    match write_log(&mut BufWriter::new(io::stdout().lock())) {
        // The reader went away (`makelog | head`): that is no error.
        Err(gone) if gone.kind() == ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}
