//! A parent that exits before its child.
//!
//! The child (`sleep 60`) is still running when the parent ends. A process
//! always has a parent, so the kernel gives the child a new one.
//!
//! ```text
//! ./target/release/orphan
//! ```
//!
//! Lesson: processes and signals.

use std::process::{self, Command};

#[expect(clippy::zombie_processes, reason = "the orphan is the experiment")]
fn main() {
    let child = Command::new("sleep")
        .arg("60")
        .spawn()
        .expect("`sleep` did not start");
    println!("parent {}, child {}", process::id(), child.id());
    println!("look now:  ps -o pid,ppid,stat,comm -p {}", child.id());
    // The parent ends here, 60 seconds before its child.
}
