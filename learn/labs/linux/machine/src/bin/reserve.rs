//! Asks for 200 MiB of memory and uses a quarter of it.
//!
//! After each step it prints what the kernel says of this process: the
//! size of its address space, the memory that is really there, and the
//! page faults so far. Then it holds still for a minute, so that you can
//! read the same figures from outside.
//!
//! ```text
//! ./target/release/reserve &
//! ```
//!
//! Lesson: virtual memory and the page cache.

use std::fs;
use std::hint::black_box;
use std::process;
use std::thread::sleep;
use std::time::Duration;

const MIB: usize = 1024 * 1024;
const RESERVED: usize = 200 * MIB;
const WRITTEN: usize = RESERVED / 4;
/// No page is smaller than this (a page is 4 KiB on most Linux machines
/// and 16 KiB on an Apple-silicon Mac), so one write every 4 096 bytes
/// reaches every page.
const STEP: usize = 4096;

/// One line of what the kernel knows now. `VmSize` and `VmRSS` are lines
/// of `/proc/self/status`. The minor faults are the 10th field of
/// `/proc/self/stat`: the 8th after the name in brackets.
fn report(when: &str) {
    let Ok(status) = fs::read_to_string("/proc/self/status") else {
        println!(
            "{when}: no /proc here; ask `ps -o vsz,rss -p {}`",
            process::id()
        );
        return;
    };
    let line = |name: &str| -> String {
        let found = status.lines().find(|l| l.starts_with(name));
        found
            .and_then(|l| l.split_whitespace().nth(1))
            .unwrap_or("?")
            .to_owned()
    };
    let stat = fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let after_name = stat.rsplit(')').next().unwrap_or("");
    let faults = after_name.split_whitespace().nth(7).unwrap_or("?");
    println!(
        "{when:<24} VmSize {:>7} kB   VmRSS {:>6} kB   minor faults {faults:>6}",
        line("VmSize:"),
        line("VmRSS:"),
    );
}

fn main() {
    println!("pid {}", process::id());
    report("at the start");

    // 200 MiB of zeros. The allocator asks the kernel for them with
    // `mmap`, and the kernel answers with addresses, not with memory.
    let mut block = vec![0u8; RESERVED];
    report("200 MiB reserved");

    // One byte written in each page of the first quarter.
    for at in (0..WRITTEN).step_by(STEP) {
        block[at] = 1;
    }
    black_box(&block);
    report("50 MiB written to");

    println!(
        "holding for 60 s:  grep -E 'VmSize|VmRSS' /proc/{}/status",
        process::id()
    );
    sleep(Duration::from_secs(60));
}
