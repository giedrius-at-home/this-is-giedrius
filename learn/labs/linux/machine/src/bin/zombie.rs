//! A parent that does not wait for its child.
//!
//! The child (`true`) exits at once. The parent never asks for its exit
//! status, so the kernel has to keep the child's entry in the process
//! table: a zombie. After 60 seconds the parent exits too, and the zombie
//! is handed to a process that does wait.
//!
//! ```text
//! ./target/release/zombie &
//! ```
//!
//! Lesson: processes and signals.

use std::process::{self, Command};
use std::thread::sleep;
use std::time::Duration;

// Clippy knows this mistake by name, and has to be told it is meant.
#[expect(clippy::zombie_processes, reason = "the zombie is the experiment")]
fn main() {
    // `spawn` is fork and exec. It returns as soon as the child runs.
    let child = Command::new("true").spawn().expect("`true` did not start");
    println!("parent {}, child {}", process::id(), child.id());
    println!("look now:  ps -o pid,ppid,stat,comm -p {}", child.id());

    // What is missing here is `child.wait()`. Rust does not wait when
    // `child` goes out of use either: reaping is the parent's own duty.
    sleep(Duration::from_secs(60));
    println!("parent {} exits without ever waiting", process::id());
}
