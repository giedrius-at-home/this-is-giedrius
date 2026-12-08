//! How long does a command take from start to finish? Run it with
//!
//! ```text
//! cargo build --release --example startup
//! target/release/examples/startup 200 /bin/true
//! sudo target/release/examples/startup 200 target/release/box run -- /bin/true
//! ```
//!
//! It runs the command the given number of times, one after another,
//! and prints the median and the fastest time in milliseconds. The
//! difference between the two lines above is what a container costs to
//! start.
//!
//! This program is given complete. It is a measuring tool, not part of
//! the build.

use std::process::{Command, Stdio};
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (runs, command) = match args.split_first() {
        Some((runs, command)) if !command.is_empty() => match runs.parse::<usize>() {
            Ok(runs) if runs > 0 => (runs, command),
            _ => usage(),
        },
        _ => usage(),
    };

    let mut millis = Vec::with_capacity(runs);
    for _ in 0..runs {
        let start = Instant::now();
        let status = Command::new(&command[0])
            .args(&command[1..])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status();
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        match status {
            Ok(status) if status.success() => millis.push(elapsed),
            Ok(status) => {
                eprintln!("startup: the command failed: {status}");
                std::process::exit(1);
            }
            Err(error) => {
                eprintln!("startup: {}: {error}", command[0]);
                std::process::exit(1);
            }
        }
    }
    millis.sort_by(f64::total_cmp);
    println!(
        "{runs} runs: median {:.2} ms, fastest {:.2} ms",
        millis[runs / 2],
        millis[0]
    );
}

fn usage() -> ! {
    eprintln!("usage: startup RUNS COMMAND [ARGS…]");
    std::process::exit(2);
}
