//! Takes memory 8 MiB at a time and uses all of it, up to 200 MiB, and then
//! stops by itself.
//!
//! Run it inside a memory limit and it does not get that far:
//!
//! ```text
//! systemd-run --user --scope -p MemoryMax=64M -p MemorySwapMax=0 ./target/release/hog
//! ```
//!
//! Lesson: namespaces and cgroups.

use std::hint::black_box;
use std::thread::sleep;
use std::time::Duration;

/// The size of one step, in MiB.
const STEP_MIB: usize = 8;
/// Where the program stops by itself, in MiB.
const MOST_MIB: usize = 200;

fn main() {
    let mut held: Vec<Vec<u8>> = Vec::new();
    for step in 1..=MOST_MIB / STEP_MIB {
        // Filling the block with ones writes to every page of it, so every
        // page becomes resident. Memory that is only reserved costs a
        // cgroup nothing; it is charged for the pages that are touched.
        held.push(black_box(vec![1u8; STEP_MIB * 1024 * 1024]));
        println!("holding {} MiB", step * STEP_MIB);
        sleep(Duration::from_millis(100));
    }
    let bytes: usize = held.iter().map(Vec::len).sum();
    println!("done: nothing stopped me at {} MiB", bytes / (1024 * 1024));
}
