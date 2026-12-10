//! `hog`: take memory a mebibyte at a time and say how far it got.
//!
//! ```text
//! hog [MEBIBYTES] [--wait]
//! ```
//!
//! It allocates one mebibyte, writes to every page of it so that the
//! kernel really has to find the memory, prints the total so far
//! (`17 MiB`), and goes on until it holds MEBIBYTES (200 if none is
//! given). Then it prints `done` and exits with status 0: it stops by
//! itself. The last line it printed before a limit killed it is the
//! measurement.
//!
//! With `--wait` it first reads one line from its standard input, so
//! that whoever started it can put it in a cgroup before it grows.
//!
//! This program is given complete. It is a measuring tool, not part of
//! the build.

use std::io::{BufRead, Write};

/// One mebibyte.
const STEP: usize = 1 << 20;
/// A page: writing one byte in each is enough to make it real.
const PAGE: usize = 4096;

fn main() {
    let mut target = 200;
    let mut wait = false;
    for arg in std::env::args().skip(1) {
        match arg.parse::<usize>() {
            Ok(mebibytes) => target = mebibytes,
            Err(_) if arg == "--wait" => wait = true,
            Err(_) => {
                eprintln!("usage: hog [MEBIBYTES] [--wait]");
                std::process::exit(2);
            }
        }
    }
    if wait {
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
    }

    let mut held: Vec<Vec<u8>> = Vec::with_capacity(target);
    let mut out = std::io::stdout().lock();
    for mebibyte in 1..=target {
        let mut block = vec![0u8; STEP];
        for page in block.chunks_mut(PAGE) {
            page[0] = 1;
        }
        held.push(block);
        let _ = writeln!(out, "{mebibyte} MiB");
        let _ = out.flush();
    }
    // Read the memory once more, so that holding it was not optimised
    // away.
    let touched: usize = held.iter().map(|block| usize::from(block[0])).sum();
    let _ = writeln!(out, "done: {touched} MiB held");
}
